//! El micrófono, el parlante y las voces del sistema. El micrófono está abierto solo mientras se
//! pide: al soltarlo se apaga entero y macOS saca el punto naranja.

use anyhow::{Result, anyhow, bail};
use benteveo_core::voice::{RATE, Resampler};
use block2::RcBlock;
use objc2::{AnyThread, exception::catch, rc::Retained, runtime::Bool};
use objc2_avf_audio::{
    AVAudioApplication, AVAudioApplicationRecordPermission, AVAudioBuffer, AVAudioEngine, AVAudioFormat, AVAudioPCMBuffer, AVAudioPlayerNode, AVAudioPlayerNodeCompletionCallbackType, AVAudioTime,
    AVAudioUnitTimePitch, AVAudioVoiceProcessingOtherAudioDuckingConfiguration, AVAudioVoiceProcessingOtherAudioDuckingLevel, AVSpeechBoundary, AVSpeechSynthesisVoice, AVSpeechSynthesizer,
    AVSpeechUtterance,
};
use objc2_foundation::NSString;
use serde::Serialize;
use std::{
    panic::AssertUnwindSafe,
    ptr::NonNull,
    sync::{
        Arc, LazyLock, Mutex,
        atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering},
        mpsc::{Receiver, RecvTimeoutError, Sender, channel},
    },
    time::{Duration, Instant},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Access {
    /// Todavía no se pidió.
    New,
    No,
    Yes,
}

pub fn access() -> Access {
    // SAFETY: solo lee el permiso.
    match unsafe { AVAudioApplication::sharedInstance().recordPermission() } {
        AVAudioApplicationRecordPermission::Granted => Access::Yes,
        AVAudioApplicationRecordPermission::Denied => Access::No,
        _ => Access::New,
    }
}

/// Muestra el pedido de macOS. Lo contesta el usuario.
pub fn ask_access(done: impl Fn(bool) + Send + 'static) {
    let b = RcBlock::new(move |yes: Bool| done(yes.as_bool()));
    // SAFETY: el sistema copia el bloque y lo llama una vez.
    unsafe { AVAudioApplication::requestRecordPermissionWithCompletionHandler(&b) };
}

/// Lo que se reproduce, todo a la misma frecuencia.
const OUT: u32 = 24_000;

enum Job {
    Listen(bool, Sender<Result<bool, String>>),
    Play(u64, Vec<f32>),
    Speed(f32),
    Check,
}

struct Shared {
    /// Cambia al callarse: lo que venía de antes ya no se reproduce.
    turn: AtomicU64,
    queued: AtomicUsize,
    playing: AtomicBool,
    mute: AtomicBool,
    hear: Box<dyn Fn(&[f32]) + Send + Sync>,
}

impl Shared {
    /// Una parte menos por oírse.
    fn less(&self) {
        // En Rust 1.101 se llama `try_update`, que no está en el mínimo con el que se compila.
        #[allow(deprecated)]
        let _ = self.queued.fetch_update(Ordering::AcqRel, Ordering::Acquire, |n| n.checked_sub(1));
    }
}

/// El audio de Benteveo. Un hilo propio maneja el motor del sistema.
#[derive(Clone)]
pub struct Audio {
    jobs: Sender<Job>,
    shared: Arc<Shared>,
}

impl Audio {
    /// `hear` recibe lo que entra por el micrófono, a 16.000 muestras por segundo.
    pub fn new(hear: impl Fn(&[f32]) + Send + Sync + 'static) -> Audio {
        let shared = Arc::new(Shared { turn: AtomicU64::new(0), queued: AtomicUsize::new(0), playing: AtomicBool::new(false), mute: AtomicBool::new(false), hear: Box::new(hear) });
        let (jobs, rx) = channel();
        let s = shared.clone();
        std::thread::Builder::new().name("audio".into()).spawn(move || work(rx, s)).expect("hilo de audio");
        Audio { jobs, shared }
    }

    /// Abre o cierra el micrófono. Devuelve si el sistema saca el eco del parlante.
    pub fn listen(&self, on: bool) -> Result<bool> {
        let (tx, rx) = channel();
        self.jobs.send(Job::Listen(on, tx)).map_err(|_| anyhow!("sin audio"))?;
        rx.recv_timeout(Duration::from_secs(8))?.map_err(|e| anyhow!(e))
    }

    /// Turno para reproducir. Deja de valer al llamar a `hush`.
    pub fn turn(&self) -> u64 {
        self.shared.turn.load(Ordering::Acquire)
    }

    pub fn play(&self, turn: u64, audio: &[f32], from: &mut Voicing) {
        if turn == self.turn() {
            self.shared.queued.fetch_add(1, Ordering::AcqRel);
            self.shared.playing.store(true, Ordering::Release);
            let _ = self.jobs.send(Job::Play(turn, from.0.push(audio)));
        }
    }

    pub fn speed(&self, x: f32) {
        let _ = self.jobs.send(Job::Speed(x));
    }

    /// Para medir sin que suene nada.
    pub fn mute(&self) {
        self.shared.mute.store(true, Ordering::Release);
    }

    /// Se calla ya.
    pub fn hush(&self) {
        self.shared.turn.fetch_add(1, Ordering::AcqRel);
        self.shared.playing.store(false, Ordering::Release);
        let _ = self.jobs.send(Job::Check);
    }

    /// Queda algo por oírse.
    pub fn playing(&self) -> bool {
        self.shared.playing.load(Ordering::Acquire) && self.shared.queued.load(Ordering::Acquire) > 0
    }
}

/// Lleva una voz a la frecuencia del parlante, pedazo a pedazo.
pub struct Voicing(Resampler);
impl Voicing {
    pub fn new(rate: u32) -> Voicing {
        Voicing(Resampler::new(rate, OUT))
    }
}

struct Rig {
    engine: Retained<AVAudioEngine>,
    player: Retained<AVAudioPlayerNode>,
    pitch: Retained<AVAudioUnitTimePitch>,
    format: Retained<AVAudioFormat>,
    mic: bool,
    echo: bool,
}

impl Rig {
    /// Sin micrófono, solo parlante: nada que pueda escuchar. Si el equipo no deja sacar el eco, sin eso.
    fn new(mic: bool, speed: f32, shared: &Arc<Shared>) -> Result<Rig> {
        // El audio del sistema corta el programa ante un formato que no le gusta: se ataja acá.
        let build = |echo| catch(AssertUnwindSafe(|| Rig::build(mic, echo, speed, shared))).unwrap_or_else(|e| Err(anyhow!("{e:?}")));
        if mic { build(true).or_else(|_| build(false)) } else { build(false) }
    }

    fn build(mic: bool, clean: bool, speed: f32, shared: &Arc<Shared>) -> Result<Rig> {
        // SAFETY: objetos propios, usados siempre desde el hilo de audio.
        unsafe {
            let engine = AVAudioEngine::new();
            let player = AVAudioPlayerNode::new();
            let pitch = AVAudioUnitTimePitch::new();
            let format = AVAudioFormat::initStandardFormatWithSampleRate_channels(AVAudioFormat::alloc(), OUT as f64, 1).ok_or_else(|| anyhow!("formato"))?;
            pitch.setRate(speed);
            let mut echo = false;
            if mic {
                let input = engine.inputNode();
                // El sistema saca el eco, el ruido y empareja el volumen.
                echo = clean && input.setVoiceProcessingEnabled_error(true).is_ok();
                if echo {
                    // Que no le baje la música al usuario más de lo inevitable.
                    input.setVoiceProcessingOtherAudioDuckingConfiguration(AVAudioVoiceProcessingOtherAudioDuckingConfiguration {
                        enableAdvancedDucking: Bool::YES,
                        duckingLevel: AVAudioVoiceProcessingOtherAudioDuckingLevel::Min,
                    });
                }
            }
            engine.attachNode(&player);
            engine.attachNode(&pitch);
            engine.connect_to_format(&player, &pitch, Some(&format));
            engine.connect_to_format(&pitch, &engine.mainMixerNode(), Some(&format));
            if mic {
                let input = engine.inputNode();
                let f = input.outputFormatForBus(0);
                let rate = f.sampleRate() as u32;
                if rate == 0 || f.channelCount() == 0 {
                    bail!("device");
                }
                let (s, down) = (shared.clone(), Mutex::new(Resampler::new(rate, RATE)));
                let tap = RcBlock::new(move |b: NonNull<AVAudioPCMBuffer>, _: NonNull<AVAudioTime>| {
                    if let Some(a) = first_channel(b.as_ref()) {
                        let a = down.lock().unwrap().push(&a);
                        (s.hear)(&a);
                    }
                });
                input.installTapOnBus_bufferSize_format_block(0, rate / 50, Some(&f), RcBlock::as_ptr(&tap));
            }
            if shared.mute.load(Ordering::Acquire) {
                engine.mainMixerNode().setOutputVolume(0.0);
            }
            engine.prepare();
            engine.startAndReturnError().map_err(|e| anyhow!("{}", e.localizedDescription()))?;
            Ok(Rig { engine, player, pitch, format, mic, echo })
        }
    }

    fn play(&self, audio: &[f32], shared: &Arc<Shared>) {
        // SAFETY: el búfer es propio, con lugar para todas las muestras.
        unsafe {
            let made = AVAudioPCMBuffer::initWithPCMFormat_frameCapacity(AVAudioPCMBuffer::alloc(), &self.format, audio.len() as u32);
            let Some(b) = made.filter(|_| !audio.is_empty()) else {
                shared.less();
                return;
            };
            b.setFrameLength(audio.len() as u32);
            std::ptr::copy_nonoverlapping(audio.as_ptr(), (*b.floatChannelData()).as_ptr(), audio.len());
            let s = shared.clone();
            let done = RcBlock::new(move |_: AVAudioPlayerNodeCompletionCallbackType| s.less());
            self.player.scheduleBuffer_completionCallbackType_completionHandler(&b, AVAudioPlayerNodeCompletionCallbackType::DataPlayedBack, RcBlock::as_ptr(&done));
            if !self.player.isPlaying() {
                self.player.play();
            }
        }
    }
}

impl Drop for Rig {
    fn drop(&mut self) {
        // SAFETY: se cierra todo lo que abrió `new`.
        unsafe {
            if self.mic {
                self.engine.inputNode().removeTapOnBus(0);
            }
            self.player.stop();
            self.engine.stop();
        }
    }
}

/// El primer canal de un búfer, venga en decimales o en enteros.
fn first_channel(b: &AVAudioPCMBuffer) -> Option<Vec<f32>> {
    // SAFETY: los punteros valen mientras vive el búfer y se leen `frameLength` muestras.
    unsafe {
        let (n, by) = (b.frameLength() as usize, b.stride().max(1));
        if n == 0 {
            return None;
        }
        let f = b.floatChannelData();
        if !f.is_null() {
            let p = (*f).as_ptr();
            return Some((0..n).map(|i| *p.add(i * by)).collect());
        }
        let i16s = b.int16ChannelData();
        if !i16s.is_null() {
            let p = (*i16s).as_ptr();
            return Some((0..n).map(|i| *p.add(i * by) as f32 / 32768.0).collect());
        }
        None
    }
}

fn work(jobs: Receiver<Job>, shared: Arc<Shared>) {
    let mut rig: Option<Rig> = None;
    let (mut wanted, mut speed, mut turn, mut used) = (false, 1.0f32, 0, Instant::now());
    loop {
        let job = match jobs.recv_timeout(Duration::from_millis(400)) {
            Ok(j) => j,
            Err(RecvTimeoutError::Timeout) => Job::Check,
            Err(RecvTimeoutError::Disconnected) => return,
        };
        // Callarse va antes que cualquier otra cosa.
        let now = shared.turn.load(Ordering::Acquire);
        if now != turn {
            turn = now;
            if let Some(r) = &rig {
                // SAFETY: nodo propio. Al parar, descarta lo que tenía en cola y avisa por cada parte.
                unsafe { r.player.stop() };
            }
        }
        match job {
            Job::Listen(on, tell) => {
                wanted = on;
                let have = rig.as_ref().is_some_and(|r| r.mic);
                if on != have {
                    drop(rig.take());
                }
                let r = if on && !have { Rig::new(true, speed, &shared).map(|r| rig.insert(r).echo).map_err(|e| e.to_string()) } else { Ok(rig.as_ref().is_some_and(|r| r.echo)) };
                wanted &= r.is_ok();
                let _ = tell.send(r);
            }
            Job::Speed(x) => {
                speed = x;
                if let Some(r) = &rig {
                    // SAFETY: nodo propio.
                    unsafe { r.pitch.setRate(x) };
                }
            }
            Job::Play(t, audio) => {
                used = Instant::now();
                if t == turn && rig.is_none() {
                    rig = Rig::new(wanted, speed, &shared).ok();
                }
                match &rig {
                    Some(r) if t == turn => {
                        // Pudo cambiar la salida justo ahora: el próximo repaso arma todo de nuevo.
                        let _ = catch(AssertUnwindSafe(|| r.play(&audio, &shared)));
                    }
                    _ => shared.less(),
                }
            }
            Job::Check => {
                // SAFETY: solo pregunta si sigue andando.
                let dead = rig.as_ref().is_some_and(|r| !unsafe { r.engine.isRunning() });
                if dead {
                    // Cambió el micrófono o los auriculares: se arma de nuevo con lo que haya.
                    drop(rig.take());
                    shared.queued.store(0, Ordering::Release);
                    rig = wanted.then(|| Rig::new(true, speed, &shared).ok()).flatten();
                }
                if !wanted && rig.is_some() && shared.queued.load(Ordering::Acquire) == 0 && used.elapsed() > Duration::from_secs(8) {
                    rig = None;
                }
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct SystemVoice {
    pub id: String,
    pub name: String,
    /// `es-MX`.
    pub lang: String,
    /// 1 común, 2 mejorada, 3 la mejor.
    pub quality: i64,
}

/// Las voces de macOS para estos idiomas, de mejor a peor.
pub fn system_voices(langs: &[&str]) -> Vec<SystemVoice> {
    // SAFETY: lista propia del sistema, solo lectura.
    let mut all: Vec<SystemVoice> = unsafe {
        AVSpeechSynthesisVoice::speechVoices()
            .iter()
            .map(|v| SystemVoice { id: v.identifier().to_string(), name: v.name().to_string(), lang: v.language().to_string(), quality: v.quality().0 as i64 })
            .collect()
    };
    // Las de broma y las robóticas no son para leer respuestas.
    all.retain(|v| langs.iter().any(|l| v.lang.starts_with(l)) && !v.id.contains(".speech.synthesis.voice.") && !v.id.contains("eloquence"));
    const NEAR: &[&str] = &["es-AR", "es-MX", "es-US", "es-ES", "en-US", "en-GB", "pt-BR"];
    all.sort_by_key(|v| (-v.quality, NEAR.iter().position(|n| *n == v.lang).unwrap_or(99), v.name.clone()));
    all.dedup_by(|a, b| a.id == b.id);
    all
}

type Piece = (Vec<f32>, u32);

/// Lee un texto con una voz de macOS, sin parlante: `on` recibe el audio. Termina antes si `on` da `false`.
pub fn system_say(text: &str, voice: &str, mut on: impl FnMut(&[f32], u32) -> bool) -> Result<()> {
    // Crear el sintetizador tarda medio segundo; el mismo, ya usado, contesta en milésimas.
    static ONE: LazyLock<Mutex<Sender<(String, String, Sender<Piece>)>>> = LazyLock::new(|| {
        let (tx, rx) = channel::<(String, String, Sender<Piece>)>();
        std::thread::Builder::new().name("voz".into()).spawn(move || synth(rx)).expect("hilo de voz");
        Mutex::new(tx)
    });
    let (tx, rx) = channel();
    ONE.lock().unwrap().send((text.into(), voice.into(), tx))?;
    let mut any = false;
    // El canal se cierra cuando no queda más.
    while let Ok((a, rate)) = rx.recv() {
        any = true;
        if !on(&a, rate) {
            break;
        }
    }
    if any { Ok(()) } else { bail!("la voz no dio audio") }
}

fn synth(jobs: Receiver<(String, String, Sender<Piece>)>) {
    // SAFETY: objetos propios de este hilo. El bloque lo copia el sistema y solo manda por un canal.
    unsafe {
        let one = AVSpeechSynthesizer::new();
        for (text, voice, out) in jobs {
            let (tx, rx) = channel::<Piece>();
            let u = AVSpeechUtterance::speechUtteranceWithString(&NSString::from_str(&text));
            u.setVoice(AVSpeechSynthesisVoice::voiceWithIdentifier(&NSString::from_str(&voice)).as_deref());
            let b = RcBlock::new(move |b: NonNull<AVAudioBuffer>| {
                // Es siempre un búfer de muestras.
                let b = b.cast::<AVAudioPCMBuffer>();
                if let Some(a) = first_channel(b.as_ref()) {
                    let _ = tx.send((a, b.as_ref().format().sampleRate() as u32));
                }
            });
            one.writeUtterance_toBufferCallback(&u, RcBlock::as_ptr(&b));
            // No avisa que terminó: manda todo seguido y después nada.
            let mut wait = Duration::from_secs(4);
            while let Ok(p) = rx.recv_timeout(wait) {
                wait = Duration::from_millis(300);
                if out.send(p).is_err() {
                    one.stopSpeakingAtBoundary(AVSpeechBoundary::Immediate);
                    break;
                }
            }
        }
    }
}
