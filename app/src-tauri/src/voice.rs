//! Hablar y escuchar. El micrófono está abierto solo con la barra a la vista y si el usuario lo
//! prendió. El audio va a un modelo de esta compu, nunca afuera, y no se guarda.

use crate::{
    prefs::{Read, system_langs},
    providers,
    session::{self, Session, State, log},
};
use benteveo_core::{
    agent::{Event, Phase},
    i18n::{LOCALES, Locale, detect, locale},
    models::Model,
    text::normalize,
    types::{Mode, Snapshot},
    voice::{self, Moment, Order, RATE, Turns, clean, half, mend, order, order_now, speakable, thanks},
};
use benteveo_macos::voice::{self as mac, Access, Audio, Voicing};
use serde::Serialize;
use serde_json::json;
use std::{
    sync::{
        Mutex, OnceLock,
        atomic::{AtomicBool, AtomicU32, Ordering},
    },
    time::{Duration, Instant},
};
use tauri::{AppHandle, Emitter, Manager};
use tokio::{
    sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel},
    task::JoinHandle,
};
use tokio_util::sync::CancellationToken;

/// Sin que nadie hable ni haya una tarea, deja de escuchar solo.
const ALONE: Duration = Duration::from_secs(60);

/// Cuánto espera lo que sigue una frase que quedó por la mitad.
const HALF: Duration = Duration::from_secs(5);
/// Una o dos palabras, con el silencio de alrededor.
const SHORT: usize = RATE as usize * 9 / 5;

/// Lo que la barra muestra de la voz.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct View {
    /// El micrófono está abierto.
    pub on: bool,
    /// Alguien está hablando.
    pub hearing: bool,
    /// Entendiendo lo que se dijo.
    pub thinking: bool,
    /// Leyendo una respuesta en voz alta.
    pub speaking: bool,
    pub heard: Option<String>,
    pub note: Option<String>,
    /// Por qué no se pudo escuchar: `mic`, `ear` o `device`.
    pub problem: Option<&'static str>,
}

enum Msg {
    Began,
    Paused(Vec<f32>),
    Resumed,
    Ended(Vec<f32>, Instant),
    Dropped,
}

#[derive(Default)]
pub struct Voice {
    audio: OnceLock<Audio>,
    turns: Mutex<Turns>,
    view: Mutex<View>,
    line: Mutex<Option<UnboundedSender<Msg>>>,
    guide: AtomicBool,
    /// El último pedido se hizo hablando.
    pub spoken: AtomicBool,
    /// La pregunta que espera un sí o un no.
    pending: Mutex<Option<u64>>,
    reading: Mutex<Option<CancellationToken>>,
    /// El sistema saca del micrófono lo que sale por el parlante.
    echo: AtomicBool,
    /// Idioma de lo último que se dijo.
    tongue: Mutex<Option<&'static Locale>>,
    last: Mutex<Option<Instant>>,
    ticks: AtomicU32,
    /// El cartel de macOS está a la vista: tocarlo no es tocar afuera.
    pub asking: AtomicBool,
    /// El atajo sigue apretado desde que se abrió la barra.
    held: Mutex<Option<Instant>>,
    talking: AtomicBool,
    pub marks: Mutex<Vec<(&'static str, f64)>>,
}

impl Voice {
    pub fn view(&self) -> View {
        self.view.lock().unwrap().clone()
    }
    pub fn mark(&self, what: &'static str, since: Instant) {
        self.marks.lock().unwrap().push((what, since.elapsed().as_secs_f64() * 1000.0));
    }
}

fn audio(app: &AppHandle) -> &'static Audio {
    // Vive tanto como la app: el hilo del micrófono no puede quedarse sin dueño.
    static ONE: OnceLock<Audio> = OnceLock::new();
    let s: State = app.state();
    let one = ONE.get_or_init(|| {
        let a = app.clone();
        let x = Audio::new(move |chunk| hear(&a, chunk));
        x.speed(s.prefs.read().unwrap().voice.speed.rate());
        x
    });
    let _ = s.voice.audio.set(one.clone());
    one
}

pub fn mute(app: &AppHandle) {
    audio(app).mute();
}
/// Para la prueba, que no abre el micrófono: hace de cuenta que el sistema saca el eco.
pub fn pretend_echo(app: &AppHandle) {
    app.state::<Session>().voice.echo.store(true, Ordering::Relaxed);
}
pub fn speed(app: &AppHandle, x: f32) {
    let s: State = app.state();
    if let Some(a) = s.voice.audio.get() {
        a.speed(x);
    }
}

fn show(app: &AppHandle, f: impl FnOnce(&mut View)) {
    let s: State = app.state();
    let now = {
        let mut v = s.voice.view.lock().unwrap();
        let before = v.clone();
        f(&mut v);
        if *v == before {
            return;
        }
        v.clone()
    };
    let _ = app.emit("voice", now);
}

/// El que escucha: el que eligió el usuario; si no, el mismo que decide, u otro de esta compu.
pub async fn ear(s: &Session) -> Option<Model> {
    let known = providers::trials();
    let hears = |m: &Model| m.server.on_this_mac() && known.get(&m.slot()).map_or(m.skills.hears, |t| t.skills.hears);
    let here: Vec<Model> = s.local().await.into_iter().filter(hears).collect();
    let want = s.prefs.read().unwrap().voice.ear.clone();
    let main = s.model.lock().unwrap().as_ref().map(|m| m.0.slot());
    let find = |slot: Option<String>| here.iter().find(|m| Some(m.slot()) == slot).cloned();
    find(want).or_else(|| find(main)).or_else(|| here.iter().min_by_key(|m| (!m.loaded, m.id.len())).cloned())
}

/// En qué idiomas puede hablar, del más probable al menos: el que eligió o, si no, lo último que
/// dijo, el que usa siempre, el de la interfaz y los de macOS. Muchos tienen la compu en inglés y
/// hablan español: esos dos van antes que los demás.
fn expected(s: &Session) -> Vec<&'static Locale> {
    let p = s.prefs.read().unwrap();
    if let Some(l) = &p.voice.lang {
        return vec![locale(l)];
    }
    let last = s.voice.tongue.lock().unwrap().map(|l| l.code.to_string());
    let known = [last, s.mind.usual_lang(), Some(p.ui_lang())].into_iter().flatten().chain(["es".into(), "en".into()]).chain(system_langs());
    let mut all: Vec<&'static Locale> = vec![];
    for l in known.map(|l| locale(&l)) {
        if !all.iter().any(|x| x.code == l.code) {
            all.push(l);
        }
    }
    all.truncate(3);
    all
}

async fn understand(app: &AppHandle, m: &Model, audio: &[f32]) -> anyhow::Result<Option<String>> {
    let s: State<'_> = app.state();
    let langs = expected(&s);
    let c = s.client();
    let text = clean(&c.hear(m, audio, &langs).await?).filter(|t| !thanks(t));
    // Una palabra suelta no alcanza para saber el idioma. Con algo en marcha se escucha en cada uno:
    // que «frená» se entienda importa más que cualquier otra cosa.
    if s.current().is_some() && audio.len() < SHORT && text.as_deref().and_then(order_now).is_none() {
        for l in &langs {
            let again = clean(&c.hear(m, audio, &[l]).await?);
            if again.as_deref().and_then(order_now).is_some() {
                return Ok(again);
            }
        }
    }
    if let Some(t) = text.as_ref().filter(|t| t.split_whitespace().count() > 2) {
        *s.voice.tongue.lock().unwrap() = Some(detect(t, langs[0].code));
    }
    Ok(text)
}

/// Prende o apaga el micrófono. Solo a pedido del usuario y con la barra a la vista.
pub async fn listen(app: &AppHandle, on: bool, guide: bool) {
    let s: State<'_> = app.state();
    s.voice.guide.store(guide, Ordering::Relaxed);
    if !on {
        return rest(app);
    }
    if s.voice.view().on || !s.shown.load(Ordering::Relaxed) {
        return;
    }
    let trouble = |why| show(app, |v| *v = View { problem: Some(why), ..Default::default() });
    if mac::access() == Access::New {
        let (tx, rx) = tokio::sync::oneshot::channel();
        let tx = Mutex::new(Some(tx));
        mac::ask_access(move |yes| {
            if let Some(tx) = tx.lock().unwrap().take() {
                let _ = tx.send(yes);
            }
        });
        s.voice.asking.store(true, Ordering::Relaxed);
        let _ = rx.await;
        s.voice.asking.store(false, Ordering::Relaxed);
        let _ = app.emit("status", s.status());
    }
    if mac::access() != Access::Yes {
        return trouble("mic");
    }
    let Some(ear) = ear(&s).await else { return trouble("ear") };
    let t0 = Instant::now();
    let a = audio(app);
    match tokio::task::spawn_blocking(move || a.listen(true)).await {
        Ok(Ok(echo)) => s.voice.echo.store(echo, Ordering::Relaxed),
        r => {
            log(json!({"kind": "voice", "error": format!("{r:?}")}));
            return trouble("device");
        }
    }
    s.voice.mark("open", t0);
    // Mientras se abría, la barra se pudo cerrar.
    if !s.shown.load(Ordering::Relaxed) {
        a.listen(false).ok();
        return;
    }
    start(app, ear);
}

/// Atiende lo que se va diciendo. `listen` ya abrió el micrófono; la prueba trae su propio audio.
pub fn start(app: &AppHandle, ear: Model) {
    let s: State = app.state();
    let mut turns = Turns::default();
    turns.held = s.voice.talking.load(Ordering::Relaxed);
    *s.voice.turns.lock().unwrap() = turns;
    *s.voice.last.lock().unwrap() = Some(Instant::now());
    let (tx, rx) = unbounded_channel();
    *s.voice.line.lock().unwrap() = Some(tx);
    show(app, |v| *v = View { on: true, speaking: v.speaking, ..Default::default() });
    let (a, m) = (app.clone(), ear.clone());
    tauri::async_runtime::spawn(async move {
        // Se carga mientras el usuario habla.
        let s: State<'_> = a.state();
        let _ = s.client().hear(&m, &[0.0; 8000], &[locale("en")]).await;
        // Y la voz, si va a contestar hablando.
        if reads(&s) != Read::Never
            && let Some(Mouth::Mac(id)) = mouth(&s, expected(&s)[0]).await
        {
            let _ = tokio::task::spawn_blocking(move || mac::system_say("a", &id, |_, _| true)).await;
        }
    });
    tauri::async_runtime::spawn(attend(app.clone(), ear, rx));
}

/// Deja de escuchar y se calla.
pub fn rest(app: &AppHandle) {
    let s: State = app.state();
    s.voice.line.lock().unwrap().take();
    s.voice.talking.store(false, Ordering::Relaxed);
    if let Some(a) = s.voice.audio.get().cloned() {
        std::thread::spawn(move || a.listen(false));
    }
    hush(app);
    show(app, |v| *v = View::default());
}

/// Deja de leer en voz alta.
pub fn hush(app: &AppHandle) {
    let s: State = app.state();
    if let Some(t) = s.voice.reading.lock().unwrap().take() {
        t.cancel();
    }
    if let Some(a) = s.voice.audio.get() {
        a.hush();
    }
    show(app, |v| v.speaking = false);
}

/// Pasó a escribir: lo que se dijo antes ya no viene al caso.
pub fn typed(app: &AppHandle) {
    app.state::<Session>().voice.spoken.store(false, Ordering::Relaxed);
    hush(app);
    show(app, |v| (v.heard, v.note) = (None, None));
}

/// Un pedazo de audio del micrófono. Corre en el hilo del sistema: acá no se espera nada.
pub fn hear(app: &AppHandle, chunk: &[f32]) {
    let s: State = app.state();
    let Some(tx) = s.voice.line.lock().unwrap().clone() else { return };
    let speaking = s.voice.view.lock().unwrap().speaking;
    if speaking && !s.voice.echo.load(Ordering::Relaxed) {
        // Sin cancelación de eco se escucharía a sí mismo.
        return;
    }
    let mut t = s.voice.turns.lock().unwrap();
    t.strict = speaking;
    t.push(chunk, &mut |m, phrase| {
        let _ = tx.send(match m {
            Moment::Began => Msg::Began,
            Moment::Paused => Msg::Paused(phrase.into()),
            Moment::Resumed => Msg::Resumed,
            Moment::Ended => Msg::Ended(phrase.into(), Instant::now()),
            Moment::Dropped => Msg::Dropped,
        });
        // Callarse no puede esperar a nadie.
        if m == Moment::Began && speaking {
            hush(app);
        }
    });
    drop(t);
    // El medidor, unas quince veces por segundo.
    if s.voice.ticks.fetch_add(1, Ordering::Relaxed).is_multiple_of(3) {
        let _ = app.emit_to("bar", "level", (voice::level(chunk) * 100.0).round() / 100.0);
    }
}

async fn attend(app: AppHandle, ear: Model, mut rx: UnboundedReceiver<Msg>) {
    let s: State<'_> = app.state();
    let guess = |audio: Vec<f32>| -> JoinHandle<Option<String>> {
        let (a, m) = (app.clone(), ear.clone());
        tokio::spawn(async move {
            let t0 = Instant::now();
            match understand(&a, &m, &audio).await {
                Ok(t) => {
                    a.state::<Session>().voice.mark("understand", t0);
                    t
                }
                Err(e) => {
                    log(json!({"kind": "voice", "error": format!("{e:#}")}));
                    None
                }
            }
        })
    };
    // Lo que se va entendiendo en cada pausa, por si era el final.
    let mut trying: Option<JoinHandle<Option<String>>> = None;
    let mut ready: Option<Option<String>> = None;
    let mut done = false;
    // Una frase que quedó por la mitad espera lo que sigue, y se entienden juntas.
    let mut kept: Option<(Vec<f32>, Instant)> = None;
    let whole = |kept: &Option<(Vec<f32>, Instant)>, a: Vec<f32>| kept.as_ref().map_or_else(|| a.clone(), |k| [&k.0[..], &a].concat());
    loop {
        let m = tokio::select! {
            m = rx.recv() => m,
            t = async { trying.as_mut().unwrap().await }, if trying.is_some() => {
                trying = None;
                let t = t.unwrap_or_default();
                if s.current().is_some() && t.as_deref().and_then(order_now) == Some(Order::Stop) {
                    // «Frená» no espera a que termine el silencio.
                    done = true;
                    said(&app, t.clone().unwrap(), Instant::now());
                }
                ready = Some(t);
                continue;
            }
            _ = tokio::time::sleep(Duration::from_secs(2)) => {
                if s.current().is_some() || s.voice.view().speaking {
                    *s.voice.last.lock().unwrap() = Some(Instant::now());
                }
                if s.voice.last.lock().unwrap().is_some_and(|t| t.elapsed() > ALONE) && !s.unattended.load(Ordering::Relaxed) {
                    rest(&app);
                }
                continue;
            }
        };
        let Some(m) = m else { return };
        *s.voice.last.lock().unwrap() = Some(Instant::now());
        match m {
            Msg::Began => {
                (trying, ready, done) = (None, None, false);
                kept = kept.filter(|k| k.1.elapsed() < HALF);
                show(&app, |v| (v.hearing, v.note) = (true, None));
            }
            Msg::Paused(a) => trying = Some(guess(whole(&kept, a))),
            Msg::Resumed => {
                if let Some(t) = trying.take() {
                    t.abort();
                }
                ready = None;
            }
            Msg::Ended(a, at) => {
                let a = whole(&kept, a);
                if done {
                    show(&app, |v| v.hearing = false);
                    continue;
                }
                show(&app, |v| (v.hearing, v.thinking) = (false, ready.is_none()));
                let t = match (ready.take(), trying.take()) {
                    (Some(t), _) => t,
                    (None, Some(t)) => t.await.unwrap_or_default(),
                    (None, None) => guess(a.clone()).await.unwrap_or_default(),
                };
                show(&app, |v| v.thinking = false);
                kept = None;
                match t {
                    Some(t) if s.current().is_none() && half(&t, detect(&t, expected(&s)[0].code)) => {
                        kept = Some((a, Instant::now()));
                        let more = expected(&s)[0].ui("voice_more", &[]);
                        show(&app, |v| (v.heard, v.note) = (Some(t), Some(more)));
                    }
                    Some(t) => said(&app, t, at),
                    None => {}
                }
                if s.voice.talking.swap(false, Ordering::Relaxed) {
                    // Soltó el atajo: ya no escucha más.
                    leave(&app);
                }
            }
            Msg::Dropped => {
                show(&app, |v| v.hearing = false);
                if s.voice.talking.swap(false, Ordering::Relaxed) {
                    leave(&app);
                }
            }
        }
    }
}

/// Cierra el micrófono sin callar lo que se esté leyendo ni borrar lo que se entendió.
fn leave(app: &AppHandle) {
    let s: State = app.state();
    s.voice.line.lock().unwrap().take();
    if let Some(a) = s.voice.audio.get().cloned() {
        std::thread::spawn(move || a.listen(false));
    }
    show(app, |v| (v.on, v.hearing, v.thinking) = (false, false, false));
}

/// Corrige el nombre de una app que se entendió mal, salvo que en la pantalla haya algo que se llame así.
fn meant(s: &Session, text: String) -> String {
    if s.current().is_some() || order(&text).is_some() {
        return text;
    }
    let said = normalize(&text);
    let on_screen = |x: &Snapshot| x.elements.iter().any(|e| e.name.chars().count() > 3 && said.ends_with(&normalize(&e.name)));
    if s.ready.lock().unwrap().as_ref().is_some_and(|r| on_screen(&r.1)) {
        return text;
    }
    mend(&text, &s.mac.spoken(), detect(&text, expected(s)[0].code)).unwrap_or(text)
}

/// Lo que dijo el usuario, ya en texto.
pub fn said(app: &AppHandle, text: String, at: Instant) {
    let s: State = app.state();
    s.voice.mark("phrase", at);
    let text = meant(&s, text);
    show(app, |v| (v.heard, v.note) = (Some(text.clone()), None));
    let what = if s.current().is_some() { order_now(&text) } else { order(&text) };
    let ask = *s.voice.pending.lock().unwrap();
    match (s.current(), what) {
        (Some(_), Some(Order::Stop)) => {
            s.voice.mark("stop", at);
            session::stop(app)
        }
        // La voz puede decir que no. El sí va con la mano: el micrófono también oye un video o a otra persona.
        (Some(h), Some(Order::No)) if h.phase() == Phase::Confirming => ask.into_iter().for_each(|id| h.answer(id, false)),
        (Some(h), Some(Order::Yes)) if h.phase() == Phase::Confirming => {
            let l = s.voice.tongue.lock().unwrap().unwrap_or_else(|| locale(&s.prefs.read().unwrap().ui_lang()));
            show(app, |v| v.note = Some(l.voice.by_hand.clone()));
        }
        (Some(_), Some(Order::No)) => session::stop(app),
        (_, Some(_)) => {}
        (_, None) => {
            s.voice.spoken.store(true, Ordering::Relaxed);
            let mode = if s.voice.guide.load(Ordering::Relaxed) { Mode::Guide } else { Mode::Do };
            session::ask(app, text, mode, session::now_ms() - at.elapsed().as_secs_f64() * 1000.0);
        }
    }
}

/// Lo que pasa en una tarea y le importa a la voz.
pub fn follow(app: &AppHandle, e: &Event) {
    let s: State = app.state();
    match e {
        Event::Confirm { id, title, detail, .. } => {
            *s.voice.pending.lock().unwrap() = Some(*id);
            read(app, format!("{title}. {detail}"));
        }
        Event::Ack { .. } => {
            *s.voice.pending.lock().unwrap() = None;
            hush(app);
        }
        Event::Cursor { .. } => *s.voice.pending.lock().unwrap() = None,
        Event::End { text, stopped, .. } => {
            *s.voice.pending.lock().unwrap() = None;
            if *stopped { hush(app) } else { read(app, text.clone()) }
        }
        _ => {}
    }
}

fn speaks(m: &Model) -> bool {
    m.server.on_this_mac() && providers::trials().get(&m.slot()).map_or(m.skills.speaks, |t| t.skills.speaks)
}

/// Cuándo se contesta hablando, con lo que eligió el usuario o lo que sabe hacer el modelo.
pub fn reads(s: &Session) -> Read {
    let main = s.model.lock().unwrap().as_ref().map(|m| m.0.clone());
    s.prefs.read().unwrap().voice.read.unwrap_or(if main.as_ref().is_some_and(speaks) { Read::Reply } else { Read::Never })
}

pub enum Mouth {
    Model(Box<Model>, String),
    Mac(String),
}

/// La voz para un texto: la elegida, la del modelo que decide o la mejor del sistema en ese idioma.
pub async fn mouth(s: &Session, l: &Locale) -> Option<Mouth> {
    let want = s.prefs.read().unwrap().voice.voice.clone();
    let main = s.model.lock().unwrap().as_ref().map(|m| m.0.clone());
    let system = |id: Option<&str>| {
        let all = mac::system_voices(&[l.code]);
        // Una voz en castellano no lee bien en inglés: ahí va la mejor de ese idioma.
        all.iter().find(|v| Some(v.id.as_str()) == id).or(all.first()).map(|v| Mouth::Mac(v.id.clone()))
    };
    match want.as_deref() {
        Some(w) if w.starts_with("mac:") => system(w.strip_prefix("mac:")),
        Some(w) => {
            let (slot, voice) = w.rsplit_once('#')?;
            let m = s.local().await.into_iter().find(|m| m.slot() == slot);
            m.map(|m| Mouth::Model(Box::new(m), voice.into())).or_else(|| system(None))
        }
        None => match main.filter(speaks) {
            Some(m) => match s.client().voices(&m).await.into_iter().next() {
                Some(v) => Some(Mouth::Model(Box::new(m), v)),
                None => system(None),
            },
            None => system(None),
        },
    }
}

fn read(app: &AppHandle, text: String) {
    let s: State = app.state();
    let on = match reads(&s) {
        Read::Never => false,
        Read::Reply => s.voice.spoken.load(Ordering::Relaxed),
        Read::Always => true,
    };
    if on {
        let a = app.clone();
        tauri::async_runtime::spawn(async move { aloud(&a, text).await });
    }
}

/// Lee un texto. Corre aparte: las acciones no lo esperan.
pub async fn aloud(app: &AppHandle, text: String) -> bool {
    let s: State<'_> = app.state();
    let t0 = Instant::now();
    hush(app);
    let l = detect(&text, &s.prefs.read().unwrap().ui_lang());
    let parts = speakable(&text, l);
    if parts.is_empty() {
        return false;
    }
    let stop = CancellationToken::new();
    *s.voice.reading.lock().unwrap() = Some(stop.clone());
    let a = audio(app);
    let turn = a.turn();
    let Some(mouth) = mouth(&s, l).await else { return false };
    if stop.is_cancelled() {
        return false;
    }
    show(app, |v| v.speaking = true);
    let began = std::sync::Arc::new(AtomicBool::new(false));
    let mut ok = true;
    for p in parts {
        let (a, b, app2) = (a.clone(), began.clone(), app.clone());
        let mut voicing: Option<(u32, Voicing)> = None;
        let mut out = move |chunk: &[f32], rate: u32| {
            if voicing.as_ref().is_none_or(|v| v.0 != rate) {
                voicing = Some((rate, Voicing::new(rate)));
            }
            if !b.swap(true, Ordering::Relaxed) {
                app2.state::<Session>().voice.mark("first_sound", t0);
            }
            a.play(turn, chunk, &mut voicing.as_mut().unwrap().1);
            a.turn() == turn
        };
        let r = match &mouth {
            Mouth::Model(m, voice) => tokio::select! {
                r = async { s.client().say(m, voice, &p, |c, r| { out(c, r); }).await } => r,
                _ = stop.cancelled() => return false,
            },
            Mouth::Mac(id) => {
                let id = id.clone();
                tokio::task::spawn_blocking(move || mac::system_say(&p, &id, out)).await.unwrap_or_else(|e| Err(e.into()))
            }
        };
        if let Err(e) = r {
            // El texto ya está en pantalla.
            log(json!({"kind": "voice", "error": format!("{e:#}")}));
            ok = false;
            break;
        }
        if stop.is_cancelled() {
            return false;
        }
    }
    while a.playing() && !stop.is_cancelled() {
        tokio::time::sleep(Duration::from_millis(40)).await;
    }
    if !stop.is_cancelled() {
        show(app, |v| v.speaking = false);
    }
    ok && !stop.is_cancelled()
}

/// Apretar el atajo abre la barra; si se mantiene apretado, además escucha hasta soltarlo.
pub fn pressed(app: &AppHandle) {
    let s: State = app.state();
    let at = Instant::now();
    *s.voice.held.lock().unwrap() = Some(at);
    let a = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_millis(350)).await;
        let s: State<'_> = a.state();
        let same = *s.voice.held.lock().unwrap() == Some(at);
        // Sin permiso todavía, no se lo pide de sorpresa: eso va con el botón.
        if same && s.shown.load(Ordering::Relaxed) && mac::access() == Access::Yes && !s.voice.view().on {
            s.voice.talking.store(true, Ordering::Relaxed);
            listen(&a, true, false).await;
            if !s.voice.view().on {
                s.voice.talking.store(false, Ordering::Relaxed);
            } else if s.voice.held.lock().unwrap().is_none() {
                released(&a);
            }
        }
    });
}

pub fn released(app: &AppHandle) {
    let s: State = app.state();
    s.voice.held.lock().unwrap().take();
    if !s.voice.talking.load(Ordering::Relaxed) || !s.voice.view().on {
        return;
    }
    let Some(tx) = s.voice.line.lock().unwrap().clone() else { return };
    let mut any = false;
    s.voice.turns.lock().unwrap().finish(&mut |m, phrase| {
        any = true;
        let _ = tx.send(if m == Moment::Ended { Msg::Ended(phrase.into(), Instant::now()) } else { Msg::Dropped });
    });
    // No llegó a decir nada, o lo que dijo ya terminó.
    if !any {
        let _ = tx.send(Msg::Dropped);
    }
}

#[derive(Serialize)]
pub struct Info {
    access: Access,
    /// Los que escuchan en esta compu.
    ears: Vec<(String, String)>,
    /// El que se usa ahora.
    ear: Option<String>,
    voices: Vec<Choice>,
    reads: Read,
    /// El modelo elegido tiene voz propia.
    own: bool,
    langs: Vec<(String, String)>,
}
#[derive(Serialize)]
pub struct Choice {
    id: String,
    name: String,
    /// El modelo que la trae. Vacío: es del sistema.
    model: Option<String>,
    lang: Option<String>,
}

#[tauri::command]
pub async fn voice_info(s: State<'_>) -> Result<Info, ()> {
    s.resolve_model().await;
    let known = providers::trials();
    let here = s.local().await;
    let hears = |m: &&Model| known.get(&m.slot()).map_or(m.skills.hears, |t| t.skills.hears);
    let mut voices = vec![];
    for m in here.iter().filter(|m| speaks(m)) {
        // Preguntarle qué voces tiene lo carga: solo si ya está cargado; si no, las que se conocen.
        let names = if m.loaded { s.client().voices(m).await } else { vec!["female".into(), "male".into()] };
        voices.extend(names.into_iter().map(|v| Choice { id: format!("{}#{v}", m.slot()), name: v, model: Some(m.name.clone()), lang: None }));
    }
    let langs: Vec<&str> = expected(&s).iter().map(|l| l.code).collect();
    voices.extend(mac::system_voices(&langs).into_iter().map(|v| Choice { id: format!("mac:{}", v.id), name: v.name, model: None, lang: Some(v.lang) }));
    let main = s.model.lock().unwrap().as_ref().map(|m| m.0.clone());
    Ok(Info {
        access: mac::access(),
        ear: ear(&s).await.map(|m| m.name),
        ears: here.iter().filter(hears).map(|m| (m.slot(), m.name.clone())).collect(),
        voices,
        reads: reads(&s),
        own: main.as_ref().is_some_and(speaks),
        langs: LOCALES.iter().map(|l| (l.code.to_string(), l.name.clone())).collect(),
    })
}

/// Un ejemplo con la voz elegida, en el idioma del usuario.
#[tauri::command]
pub async fn voice_sample(app: AppHandle) -> bool {
    let text = expected(&app.state::<Session>())[0].voice.sample.clone();
    aloud(&app, text).await
}

#[tauri::command]
pub async fn voice_listen(app: AppHandle, on: bool, guide: bool) {
    listen(&app, on, guide).await;
}

#[tauri::command]
pub fn voice_hush(app: AppHandle) {
    hush(&app);
}
