//! Bucle del agente: observar, decidir, comprobar que se puede, actuar y verificar.

use crate::{
    context::{Budget, Parts, REPLY},
    draft,
    fast::{self, Apps},
    i18n::{Locale, detect, related},
    keys::Chord,
    ledger::{Ledger, Span},
    models::{Ask, Client, Model, Trouble, Usage, Window},
    prompt,
    safety::{Blocked, Context, Risk, Verdict, check, locked},
    text::{clip, normalize},
    types::{Action, Element, Mode, Plan, Rect, Role, Snapshot},
    view::View,
};
use anyhow::Result;
use serde::Serialize;
use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicU8, AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};
use tokio::sync::{Notify, mpsc::UnboundedSender};
use tokio_util::sync::CancellationToken;

/// Lo que falta esperar después de una acción para que la pantalla se quede quieta.
#[derive(Clone, Copy, Debug)]
pub struct Rest {
    pub since: Instant,
    pub calm: Duration,
    pub cap: Duration,
}

/// Lo que el motor necesita del sistema operativo. Cada sistema trae su versión.
pub trait Desktop: Apps + Send + Sync + 'static {
    /// Lee la ventana de adelante. `hint` es el pedido, para priorizar qué entra en la lista.
    fn observe(&self, hint: &str) -> Result<Snapshot>;
    /// Ejecuta una acción. Tiene que mirar `stop` antes de cada evento. `real` pide mouse simulado
    /// en vez de la vía directa.
    fn act(&self, a: &Action, snap: Option<&Snapshot>, real: bool, stop: &CancellationToken) -> Result<Outcome>;
    /// Espera a que la pantalla cambie y se quede quieta durante `calm`, con un tope. Devuelve si cambió.
    fn settle(&self, since: Instant, calm: Duration, cap: Duration, stop: &CancellationToken) -> bool;
    /// Espera solo a que la app responda, aunque siga la animación.
    fn stir(&self, since: Instant, cap: Duration, stop: &CancellationToken) -> bool {
        self.settle(since, Duration::from_millis(80), cap, stop)
    }
    /// Sigue mirando hasta que la pantalla se queda quieta. Devuelve si el contenido dejó de ser `same`.
    fn watch(&self, hint: &str, rest: Rest, stop: &CancellationToken, same: &dyn Fn(Snapshot) -> bool) -> bool {
        self.settle(rest.since, rest.calm, rest.cap, stop);
        self.observe(hint).is_ok_and(|s| !same(s))
    }
    /// Imagen de una zona, sin la capa de Benteveo.
    fn image(&self, area: Rect) -> Option<Vec<u8>>;
    /// Espera a que el usuario toque algo (modo enseñar).
    fn await_user(&self, stop: &CancellationToken) {
        self.settle(Instant::now(), Duration::from_millis(80), Duration::from_secs(120), stop);
    }
}

#[derive(Clone, Debug, Default)]
pub struct Outcome {
    /// Por qué no se pudo, si no se pudo.
    pub failed: Option<String>,
    /// Se hizo por la vía directa: si no tuvo efecto, vale probar con el mouse.
    pub soft: bool,
}

#[derive(Clone, Debug, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Event {
    /// Se entendió el pedido: el cursor ya se ve.
    Ack {
        label: String,
    },
    /// A dónde va el cursor y qué va a hacer.
    Cursor {
        to: Option<Rect>,
        label: String,
    },
    /// Marca en pantalla dónde tocar (modo enseñar).
    Mark {
        at: Rect,
        label: String,
    },
    Say {
        text: String,
    },
    Confirm {
        id: u64,
        risk: Risk,
        title: String,
        detail: String,
    },
    Released {
        text: String,
    },
    Resumed,
    Context {
        used: u32,
        total: u32,
        known: bool,
        parts: Parts,
        folded: usize,
    },
    /// Lo que se sabe del usuario y entra en este pedido.
    Recall {
        facts: Vec<String>,
    },
    End {
        ok: bool,
        stopped: bool,
        text: String,
    },
}

#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Working = 0,
    Confirming = 1,
    Released = 2,
    Guiding = 3,
    Ended = 4,
}

#[derive(Default)]
struct Inbox {
    corrections: Vec<String>,
    answer: Option<(u64, bool)>,
}

/// Mando de una tarea en curso.
#[derive(Clone)]
pub struct Handle(Arc<Shared>);

struct Shared {
    stop: CancellationToken,
    inbox: Mutex<Inbox>,
    /// Se corta lo que se está pensando: llegó una corrección o el usuario tomó el control.
    bump: Notify,
    epoch: AtomicU64,
    phase: AtomicU8,
    /// Corta solo la acción en curso: al soltar el control, no termina de escribir.
    acting: Mutex<CancellationToken>,
    /// Adónde avisar, en el momento, que se soltó o se retomó el control.
    tell: Mutex<Option<(UnboundedSender<Event>, String)>>,
}

impl Default for Handle {
    fn default() -> Self {
        Handle(Arc::new(Shared {
            acting: Mutex::default(),
            tell: Mutex::default(),
            stop: CancellationToken::new(),
            inbox: Mutex::default(),
            bump: Notify::new(),
            epoch: AtomicU64::new(0),
            phase: AtomicU8::new(0),
        }))
    }
}

impl Handle {
    /// Frena todo, incluidas las acciones en cola.
    pub fn stop(&self) {
        self.0.stop.cancel();
    }
    pub fn stopped(&self) -> bool {
        self.0.stop.is_cancelled()
    }
    pub fn phase(&self) -> Phase {
        match self.0.phase.load(Ordering::Acquire) {
            1 => Phase::Confirming,
            2 => Phase::Released,
            3 => Phase::Guiding,
            4 => Phase::Ended,
            _ => Phase::Working,
        }
    }
    fn set(&self, p: Phase) {
        self.0.phase.store(p as u8, Ordering::Release);
    }
    fn bump(&self) {
        self.0.epoch.fetch_add(1, Ordering::AcqRel);
        self.0.acting.lock().unwrap().cancel();
        self.0.bump.notify_waiters();
    }
    fn action_token(&self) -> CancellationToken {
        let t = self.0.stop.child_token();
        *self.0.acting.lock().unwrap() = t.clone();
        t
    }
    fn epoch(&self) -> u64 {
        self.0.epoch.load(Ordering::Acquire)
    }
    /// Suma o cambia una instrucción sin empezar de nuevo.
    pub fn correct(&self, text: &str) {
        self.0.inbox.lock().unwrap().corrections.push(text.trim().to_string());
        self.resume();
    }
    /// El usuario movió el mouse o escribió: Benteveo suelta el control.
    pub fn release(&self) -> bool {
        let tell = self.0.tell.lock().unwrap();
        let ok = self.pass(Phase::Working, Phase::Released);
        if ok {
            self.bump();
            // No espera a que el motor termine el paso: el usuario ya tiene el control.
            if let Some((tx, text)) = &*tell {
                let _ = tx.send(Event::Released { text: text.clone() });
            }
        }
        ok
    }
    pub fn resume(&self) {
        let tell = self.0.tell.lock().unwrap();
        let back = self.pass(Phase::Released, Phase::Working);
        self.bump();
        if back && let Some((tx, _)) = &*tell {
            let _ = tx.send(Event::Resumed);
        }
    }
    fn pass(&self, from: Phase, to: Phase) -> bool {
        self.0.phase.compare_exchange(from as u8, to as u8, Ordering::AcqRel, Ordering::Acquire).is_ok()
    }
    /// Arranca la tarea. Si el usuario tomó el control mientras se preparaba, lo sigue teniendo.
    fn begin(&self, mode: Mode, tx: &UnboundedSender<Event>, text: String) {
        let mut tell = self.0.tell.lock().unwrap();
        if mode == Mode::Guide {
            self.set(Phase::Guiding);
        } else if self.phase() == Phase::Released {
            let _ = tx.send(Event::Released { text: text.clone() });
        } else {
            self.set(Phase::Working);
        }
        *tell = Some((tx.clone(), text));
    }
    /// Espera mientras el usuario tenga el control. Dice si hubo que esperar.
    async fn wait_control(&self) -> bool {
        let held = self.phase() == Phase::Released;
        while self.phase() == Phase::Released {
            let epoch = self.epoch();
            if self.phase() == Phase::Released {
                self.changed(epoch).await;
            }
        }
        held
    }
    pub fn answer(&self, id: u64, yes: bool) {
        self.0.inbox.lock().unwrap().answer = Some((id, yes));
        self.0.bump.notify_waiters();
    }
    /// Espera a que pase algo desde `epoch`, sin perder avisos.
    async fn changed(&self, epoch: u64) {
        loop {
            let n = self.0.bump.notified();
            tokio::pin!(n);
            n.as_mut().enable();
            if self.epoch() != epoch {
                return;
            }
            n.await;
        }
    }
}

pub struct Config {
    pub model: Option<Model>,
    /// El que ubica en la imagen lo que el sistema no describe.
    pub eyes: Option<Model>,
    pub window: Window,
    pub ui_lang: String,
    /// Lo que se sabe del usuario y viene al caso.
    pub about: Vec<String>,
    /// El pedido sin apodos, para el camino corto.
    pub plain: Option<String>,
    pub blocked: Blocked,
    pub mode: Mode,
    pub max_steps: usize,
    /// Cuánto espera a que el cursor llegue antes de tocar.
    pub glide: Duration,
}

#[derive(Debug, Default, Serialize)]
pub struct Report {
    pub ok: bool,
    pub stopped: bool,
    pub text: String,
    pub steps: Vec<String>,
    pub corrections: Vec<String>,
    /// Idioma en que habló el usuario.
    pub lang: &'static str,
    /// Lo mismo, dicho para el usuario y en su idioma.
    pub did: Vec<String>,
    pub confirmed: Vec<(Risk, String, bool)>,
    pub blocked: bool,
    pub model_calls: u32,
    pub first_action_ms: Option<f64>,
    pub total_ms: f64,
    pub spans: Vec<Span>,
}

pub struct Agent {
    pub desktop: Arc<dyn Desktop>,
    pub client: Arc<Client>,
    /// Lo tiene quien aprende en segundo plano. Un pedido espera a que termine: competir por el
    /// modelo, o cortarlo a la mitad, sale más caro.
    pub quiet: tokio::sync::Mutex<()>,
}

enum Flow {
    Next,
    Replan,
    End { ok: bool, text: String },
}

enum Interrupt {
    Stopped,
    Bumped,
    Failed(String),
}

/// Un pedido al modelo en curso. Si nadie lo espera más, se corta.
struct Busy(tokio::task::JoinHandle<Result<(String, Usage)>>);
impl Drop for Busy {
    fn drop(&mut self) {
        self.0.abort();
    }
}

struct Task<'a> {
    agent: &'a Agent,
    cfg: &'a Config,
    h: &'a Handle,
    tx: &'a UnboundedSender<Event>,
    led: Ledger,
    loc: &'static Locale,
    request: String,
    corrections: Vec<String>,
    /// Cómo se veía la pantalla antes de usar una opción de menú.
    was: Option<u64>,
    /// Lo que falta esperar de la última acción.
    rest: Option<Rest>,
    /// Lo que el modelo ya leyó.
    view: View,
    screen: String,
    /// Cuánto entra de cada cosa en el contexto de este modelo.
    budget: Budget,
    /// Lo que se escribió en este pedido.
    typed: Vec<String>,
    /// App que ya estaba leída al llegar el pedido.
    home: Option<String>,
    /// Con cuántas correcciones ya se buscó la respuesta en la pantalla.
    looked: Option<usize>,
    history: Vec<String>,
    did: Vec<String>,
    confirmed: Vec<(Risk, String, bool)>,
    blocked: bool,
    calls: u32,
    cursor_at: Instant,
    confirm_id: u64,
    /// Lo último que se le pidió al modelo, si todavía no terminó.
    busy: Option<Busy>,
}

/// Lectura de la pantalla hecha al abrir la barra, que el modelo ya tiene leída.
pub struct Ready {
    pub screen: Snapshot,
    /// Nada cambió desde entonces: sirve también para actuar.
    pub current: bool,
}

impl Agent {
    /// Lleva un pedido de punta a punta.
    pub async fn run(&self, request: &str, cfg: &Config, h: &Handle, tx: &UnboundedSender<Event>, t0: Instant, ready: Option<Ready>) -> Report {
        let loc = detect(request, &cfg.ui_lang);
        let mut t = Task {
            agent: self,
            cfg,
            h,
            tx,
            led: Ledger::new(t0),
            loc,
            request: request.trim().to_string(),
            corrections: vec![],
            looked: None,
            home: None,
            was: None,
            rest: None,
            view: View::knowing(prompt::about(&cfg.about)),
            screen: String::new(),
            budget: Budget::WIDE,
            typed: vec![],
            history: vec![],
            did: vec![],
            confirmed: vec![],
            blocked: false,
            calls: 0,
            cursor_at: t0,
            confirm_id: 0,
            busy: None,
        };
        h.begin(cfg.mode, tx, loc.ui("released", &[]));
        let (ok, text) = tokio::select! {
            biased;
            _ = h.0.stop.cancelled() => (false, String::new()),
            r = t.work(ready) => r,
        };
        let stopped = h.stopped();
        h.set(Phase::Ended);
        *h.0.tell.lock().unwrap() = None;
        let text = if stopped { loc.ui("stopped", &[]) } else { text };
        let _ = tx.send(Event::End { ok: ok && !stopped, stopped, text: text.clone() });
        Report {
            ok: ok && !stopped,
            stopped,
            text,
            steps: t.history,
            corrections: t.corrections,
            lang: t.loc.code,
            did: t.did,
            confirmed: t.confirmed,
            blocked: t.blocked,
            model_calls: t.calls,
            first_action_ms: t.led.at("first_action"),
            total_ms: t.led.elapsed(),
            spans: t.led.spans(),
        }
    }
}

impl Task<'_> {
    fn send(&self, e: Event) {
        let _ = self.tx.send(e);
    }
    fn label(&self, k: &str, x: &str) -> String {
        self.loc.label(k, &clip(x, 32))
    }
    /// Lo que pidió abrir no está. Solo antes del primer paso: después ya encontró por dónde.
    fn missing(&self, snap: &Snapshot) -> Option<String> {
        if self.cfg.mode != Mode::Do || !self.history.is_empty() || !self.corrections.is_empty() {
            return None;
        }
        fast::missing(&self.request, snap, &*self.agent.desktop, self.loc)
    }
    /// No está instalada. Si hay parecidas, pregunta por ellas.
    fn no_app(&self, x: &str) -> String {
        match self.agent.desktop.similar(x) {
            v if v.is_empty() => self.loc.ui("err_app", &[("x", x)]),
            v => self.loc.ui("err_app_near", &[("x", x), ("near", &v.join(", "))]),
        }
    }
    fn stuck(&self, why: &str) -> (bool, String) {
        (false, self.loc.ui("err_stuck", &[("x", why)]))
    }

    async fn work(&mut self, ready: Option<Ready>) -> (bool, String) {
        let fits = self.share();
        let mut ready = ready.filter(|r| !self.cfg.blocked.covers(&r.screen)).and_then(|mut r| {
            prompt::fit(&mut r.screen, &self.budget);
            self.home = Some(r.screen.bundle.clone());
            self.view.show(&mut r.screen.clone(), &self.budget);
            r.current.then_some(r.screen)
        });
        // Señal inmediata, antes de leer o pensar nada.
        self.send(Event::Ack { label: self.label("thinking", "") });
        self.led.mark("ack");

        if self.cfg.mode == Mode::Do {
            let from = Instant::now();
            let plain = self.cfg.plain.as_ref().unwrap_or(&self.request).clone();
            let mut quick = fast::parse(&plain, ready.as_ref(), &*self.agent.desktop, &self.cfg.ui_lang);
            self.led.span("fast_path", from, None);
            // Puede nombrar algo que está a la vista. La lectura le sirve igual al modelo.
            if quick.is_none() && ready.is_none() {
                ready = self.observe().await.ok().filter(|s| !self.cfg.blocked.covers(s));
                quick = ready.as_ref().and_then(|s| fast::parse(&plain, Some(s), &*self.agent.desktop, &self.cfg.ui_lang));
            }
            if let Some(q) = quick {
                self.loc = q.locale;
                if !q.which.is_empty() {
                    return (false, self.loc.ui("which_app", &[("x", &q.which.join(", "))]));
                }
                'steps: for a in &q.steps {
                    loop {
                        self.h.wait_control().await;
                        match self.step(a, ready.as_ref(), true).await {
                            Flow::End { ok, text } => return (ok, text),
                            Flow::Next => break,
                            Flow::Replan if self.pending() > 0 || self.h.stopped() => break 'steps,
                            // El usuario tomó el control antes de que se hiciera: queda por hacer.
                            Flow::Replan => {}
                        }
                    }
                }
                if q.rest.is_none() && self.pending() == 0 {
                    return (true, self.label("done", ""));
                }
            }
        }
        if self.cfg.model.is_none() {
            return (false, self.loc.ui("err_nomodel", &[]));
        }
        if !fits {
            return self.full();
        }
        if !self.cfg.about.is_empty() {
            self.send(Event::Recall { facts: self.cfg.about.clone() });
        }
        self.think(ready).await
    }

    /// Reparte el contexto según lo que dijo el usuario hasta ahora. `false` si no entra.
    fn share(&mut self) -> bool {
        let Some(m) = &self.cfg.model else { return true };
        let b = Budget::new(self.cfg.window, self.agent.client.density(m), prompt::system(self.cfg.mode).len(), self.said().len());
        self.budget = b.unwrap_or(self.budget);
        b.is_some()
    }

    /// No entra: por un contexto chico o por un pedido demasiado largo. Nunca se recorta en silencio.
    fn full(&self) -> (bool, String) {
        let m = self.cfg.model.as_ref().expect("hay modelo");
        let short = Budget::new(self.cfg.window, self.agent.client.density(m), prompt::system(self.cfg.mode).len(), 200).is_some();
        (false, self.loc.ui(if short { "err_long" } else { "err_small" }, &[("n", &self.cfg.window.tokens.to_string()), ("m", &m.name)]))
    }

    fn pending(&self) -> usize {
        self.h.0.inbox.lock().unwrap().corrections.len()
    }

    async fn think(&mut self, ready: Option<Snapshot>) -> (bool, String) {
        // Partes del pedido: evita que un modelo chico dé por terminado algo a medias.
        let parts = 1 + self.loc.fast.then.find_iter(&normalize(&self.request)).count();
        let mut ready = ready.filter(|_| self.history.is_empty());
        let mut idle = 0;
        for round in 0..self.cfg.max_steps {
            if self.h.wait_control().await {
                ready = None;
            }
            let epoch = self.h.epoch();
            let new: Vec<String> = std::mem::take(&mut self.h.0.inbox.lock().unwrap().corrections);
            if !new.is_empty() {
                self.corrections.extend(new);
                if !self.share() {
                    return self.full();
                }
            }

            // El modelo piensa mientras la pantalla termina de acomodarse. Si el contenido cambia, lo
            // pensado se descarta: nunca se actúa sobre una pantalla vieja.
            let mut again = 0;
            let (snap, plan) = loop {
                let mut snap = match ready.take() {
                    Some(s) => s,
                    None => match self.observe_after().await {
                        Ok(s) => s,
                        Err(e) => return self.stuck(&e.to_string()),
                    },
                };
                if self.cfg.blocked.covers(&snap) {
                    self.blocked = true;
                    return (false, self.loc.ui("blocked_app", &[("app", &snap.app)]));
                }
                if (again >= 3 || snap.poor()) && self.rest.is_some() {
                    self.finish_rest().await;
                    continue;
                }
                let watch = self.rest.map(|r| self.watch(r, snap.fingerprint()));
                self.screen = self.view.show(&mut snap, &self.budget).to_string();
                let looked = self.looked;
                if let Some(plan) = unless(self.decide(&snap, epoch), watch).await {
                    self.rest = None;
                    break (snap, plan);
                }
                self.looked = looked;
                again += 1;
                self.led.span("again", Instant::now(), None);
            };
            let plan = match plan {
                Ok(p) => p,
                Err(Interrupt::Stopped) => return (false, String::new()),
                Err(Interrupt::Bumped) => continue,
                Err(Interrupt::Failed(e)) => return (false, e),
            };
            if plan.steps.is_empty() {
                if plan.done || plan.say.is_some() {
                    return (plan.done, plan.say.unwrap_or_else(|| self.label("done", "")));
                }
                idle += 1;
                self.history.push("you returned no steps: choose one or say why it cannot be done".into());
                if idle > 1 {
                    return self.stuck(&self.label("nochange", ""));
                }
                continue;
            }
            if let Some(x) = self.missing(&snap).filter(|x| fast::astray(x, &plan.steps[0], &snap)) {
                return (false, self.no_app(&x));
            }
            let before = self.history.len();
            let (mut flow, mut cur) = (Flow::Next, snap);
            for (i, a) in plan.steps.iter().enumerate() {
                let a = if i == 0 {
                    a.clone()
                } else {
                    // Cada paso se comprueba sobre la pantalla nueva: el elemento tiene que seguir ahí.
                    if leaves(&plan.steps[i - 1], &cur) {
                        self.finish_rest().await;
                    }
                    let Ok(mut now) = self.observe().await else { break };
                    let mut next = rebind(a, &cur, &now);
                    if next.is_none() && self.rest.is_some() {
                        self.finish_rest().await;
                        now = match self.observe().await {
                            Ok(s) => s,
                            Err(_) => break,
                        };
                        next = rebind(a, &cur, &now);
                    }
                    let Some(b) = next else { break };
                    cur = now;
                    b
                };
                flow = self.step(&a, Some(&cur), false).await;
                if !matches!(flow, Flow::Next) || self.h.epoch() != epoch {
                    break;
                }
            }
            match flow {
                Flow::End { ok, text } => return (ok, text),
                Flow::Replan if self.repeating() => return self.stuck(&self.label("nochange", "")),
                Flow::Replan => continue,
                Flow::Next => {}
            }
            if self.h.epoch() != epoch {
                continue;
            }
            let did = self.history.len() - before;
            let worked = self.history.last().is_some_and(|h| !h.ends_with(NO_EFFECT));
            if plan.done && did == plan.steps.len() && worked && (self.history.len() >= parts || round > 0) {
                return (true, plan.say.unwrap_or_else(|| self.label("done", "")));
            }
            if self.repeating() {
                return self.stuck(&self.label("nochange", ""));
            }
        }
        (false, self.loc.ui("err_steps", &[]))
    }

    /// Todo lo que dijo el usuario en este pedido.
    fn said(&self) -> String {
        std::iter::once(&self.request).chain(&self.corrections).cloned().collect::<Vec<_>>().join("\n")
    }

    fn asked(&self) -> bool {
        std::iter::once(&self.request).chain(&self.corrections).any(|t| self.loc.asks(t))
    }

    /// Un modelo chico contesta «no se puede» o «listo» antes de tiempo: se lo deja recién cuando corresponde.
    fn may<'a>(&'a self, look: bool, skip: &'a [String], shut: &'a [u32]) -> prompt::May<'a> {
        let tried = self.history.iter().filter(|h| h.ends_with(NO_EFFECT) || h.contains(": failed")).count();
        prompt::May { say: self.asked() || tried > 0 || self.history.len() >= 6, finish: !self.history.is_empty(), look, skip, shut, pressed: prompt::just_pressed(&self.history), find: false }
    }

    /// Tres veces lo mismo, tres intentos sin efecto, o ir y venir entre dos cosas.
    fn repeating(&self) -> bool {
        let last = |n: usize| self.history.len().checked_sub(n).map(|from| &self.history[from..]);
        let same = |l: &[String]| l.iter().all(|x| x == &l[0]);
        last(3).is_some_and(|l| same(l) || l.iter().all(|x| x.ends_with(NO_EFFECT) || x.contains(": failed")))
            || last(6).is_some_and(|l| l.iter().collect::<std::collections::HashSet<_>>().len() == 2)
            // Lo mismo tres veces, aunque haya hecho otras cosas en el medio. Desplazarse sí se repite.
            || self.history.last().is_some_and(|x| !x.starts_with("scrolled") && self.history.iter().filter(|h| *h == x).count() >= 3)
    }

    /// Lee la pantalla. Si después de una opción de menú se ve igual, la app todavía no mostró el
    /// resultado: se espera el próximo cambio, con un tope, y se vuelve a leer.
    async fn observe_after(&mut self) -> Result<Snapshot> {
        let mut s = self.observe().await?;
        // Una app recién abierta muestra la ventana antes que su contenido.
        for _ in 0..4 {
            if !(s.poor() && self.history.last().is_some_and(|h| h.starts_with("opened app"))) {
                break;
            }
            let token = self.h.action_token();
            self.settle(Instant::now(), Duration::from_millis(120), Duration::from_millis(400), &token).await;
            s = self.observe().await?;
        }
        let was = self.was.take();
        let from = Instant::now();
        let epoch = self.h.epoch();
        while was == Some(s.fingerprint()) && from.elapsed() < Duration::from_millis(800) && self.h.epoch() == epoch {
            let token = self.h.action_token();
            self.stir(Instant::now(), Duration::from_millis(200), &token).await;
            s = self.observe().await?;
        }
        Ok(s)
    }

    async fn observe(&mut self) -> Result<Snapshot> {
        let from = Instant::now();
        let (d, hint) = (self.agent.desktop.clone(), self.request.clone());
        let mut s = tokio::task::spawn_blocking(move || d.observe(&hint)).await??;
        if self.home.as_ref() != Some(&s.bundle) {
            prompt::trim(&mut s, &self.request);
        }
        prompt::fit(&mut s, &self.budget);
        self.led.span("observe", from, Some(serde_json::json!({"elements": s.elements.len()})));
        Ok(s)
    }

    /// Una pregunta se contesta primero con lo que ya se ve. Recién si no está, se sale a buscar.
    async fn decide(&mut self, snap: &Snapshot, epoch: u64) -> Result<Plan, Interrupt> {
        if self.cfg.mode == Mode::Do && self.asked() && self.looked != Some(self.corrections.len()) {
            self.looked = Some(self.corrections.len());
            let p = self.consult(snap, epoch, true).await?;
            if p.say.is_some() || !p.steps.is_empty() {
                return Ok(p);
            }
        }
        self.consult(snap, epoch, false).await
    }

    /// Un servidor local al que se le corta un pedido olvida lo que ya leyó, y releerlo cuesta varios
    /// segundos. Conviene dejar que lo descartado termine, sin usarlo, y recién ahí pedir otra cosa.
    async fn drain(&mut self) -> Result<(), Interrupt> {
        // Se queda en su lugar mientras se espera: si esta espera también se descarta, sigue corriendo.
        let Some(b) = self.busy.as_mut() else { return Ok(()) };
        if !self.cfg.model.as_ref().is_some_and(|m| m.server.on_this_mac()) {
            self.busy = None;
            return Ok(());
        }
        let from = Instant::now();
        let r = tokio::select! {
            biased;
            _ = self.h.0.stop.cancelled() => Err(Interrupt::Stopped),
            _ = &mut b.0 => Ok(()),
            // Una respuesta larga tarda más que volver a leer.
            _ = tokio::time::sleep(Duration::from_millis(1400)) => Ok(()),
        };
        self.busy = None;
        self.led.span("drain", from, None);
        r
    }

    async fn consult(&mut self, snap: &Snapshot, epoch: u64, look: bool) -> Result<Plan, Interrupt> {
        let model = self.cfg.model.as_ref().expect("hay modelo");
        let shut = locked(snap, &self.said(), &self.typed);
        // Recién al empezar: después ya está donde tiene que estar.
        let fresh = !look && self.cfg.mode == Mode::Do && self.corrections.is_empty() && !self.history.iter().any(|h| h.starts_with("opened app"));
        let other = if fresh { fast::elsewhere(&self.request, snap, &*self.agent.desktop, self.loc) } else { None };
        let (user, folded) = prompt::user(&prompt::Turn {
            request: &self.request,
            corrections: &self.corrections,
            history: &self.history,
            snap,
            mode: self.cfg.mode,
            asks: look,
            lang: &self.loc.name,
            shut: &shut,
            screen: &self.screen,
            steps: self.budget.steps,
            find: self.finds(snap),
            other: other.as_deref(),
        });
        let image = if snap.sparse() && model.skills.sees {
            let (d, area, from) = (self.agent.desktop.clone(), snap.frame, Instant::now());
            let j = tokio::task::spawn_blocking(move || d.image(area)).await.ok().flatten();
            self.led.span("image", from, None);
            j
        } else {
            None
        };
        let skip = prompt::skip(&self.history, &self.said(), snap);
        let may = prompt::May { find: self.finds(snap), ..self.may(look, &skip, &shut) };
        let ask = Ask {
            system: prompt::system(self.cfg.mode),
            user,
            image_jpeg: image,
            grammar: Some(prompt::grammar(snap, self.cfg.mode, may)),
            schema: Some(prompt::schema(self.cfg.mode, may)),
            max_tokens: REPLY,
            ..Default::default()
        };
        let note = self.view.known();
        let sizes = [ask.system.len(), self.screen.len() - note, note, ask.user.len() - self.screen.len()];
        // Para revisar pruebas: la parte del pedido que va después de la pantalla.
        let tail = std::env::var_os("BENTEVEO_TAIL").and_then(|_| ask.user.rfind("Selected:").or(ask.user.rfind("STEPS DONE:")).map(|i| ask.user[i..].to_string()));
        self.drain().await?;
        drop(self.agent.quiet.lock().await);
        let from = Instant::now();
        self.calls += 1;
        let (mut aimed, mut said) = (false, 0);
        let (tx, loc) = (self.tx.clone(), self.loc);
        let mut cursor_at = None;
        let r = {
            let (part, mut parts) = tokio::sync::mpsc::unbounded_channel::<String>();
            let (client, model) = (self.agent.client.clone(), model.clone());
            let mut heard = |partial: &str| {
                if !aimed && let Some(e) = prompt::early_target(partial).and_then(|n| snap.get(n)) {
                    // Ya se sabe a dónde va: el cursor sale mientras el modelo termina de escribir.
                    aimed = true;
                    cursor_at = Some(Instant::now());
                    let _ = tx.send(Event::Cursor { to: Some(e.rect), label: loc.label("clicking", &clip(&e.name, 32)) });
                }
                if let Some(s) = prompt::partial_say(partial).filter(|s| s.len() > said) {
                    said = s.len();
                    let _ = tx.send(Event::Say { text: s });
                }
            };
            // Corre aparte: si hay que descartarlo, puede terminar solo (ver `drain`).
            let job = tokio::spawn(async move { client.ask(&model, &ask, |p| drop(part.send(p.to_string()))).await });
            let busy = self.busy.insert(Busy(job));
            let mut slow = false;
            let r = loop {
                tokio::select! {
                    biased;
                    _ = self.h.0.stop.cancelled() => return Err(Interrupt::Stopped),
                    _ = self.h.changed(epoch) => return Err(Interrupt::Bumped),
                    Some(p) = parts.recv() => heard(&p),
                    r = &mut busy.0 => break r,
                    // Cargar un modelo lleva varios segundos: que no parezca colgado.
                    _ = tokio::time::sleep_until((from + SLOW).into()), if !slow => {
                        slow = true;
                        let _ = tx.send(Event::Cursor { to: None, label: loc.label("slow", "") });
                    }
                }
            };
            self.busy = None;
            r.unwrap_or_else(|e| Err(e.into()))
        };
        let (out, u): (String, Usage) = r.map_err(|e| Interrupt::Failed(self.trouble(&e)))?;
        if let Some(c) = cursor_at {
            self.cursor_at = c;
        }
        self.led.span("decide", from, Some(serde_json::json!({"prompt": u.prompt, "cached": u.cached, "output": u.output, "folded": folded, "first_token_ms": u.first_token_ms.round(), "tail": tail, "out": tail.is_some().then_some(&out)})));
        self.send(Event::Context {
            used: u.prompt + u.output,
            total: self.cfg.window.tokens,
            known: self.cfg.window.known,
            parts: Parts::split(u.prompt, u.output, sizes[0], sizes[1], sizes[2], sizes[3]),
            folded,
        });
        prompt::parse(&out).ok_or_else(|| Interrupt::Failed(self.loc.ui("trouble_other", &[("x", &clip(&out, 80))])))
    }

    fn trouble(&self, e: &anyhow::Error) -> String {
        let t = Trouble::of(e);
        self.loc.ui(t.key(), &[("x", &t.to_string())])
    }

    /// Hay quien busque en la imagen, y hace falta.
    fn finds(&self, snap: &Snapshot) -> bool {
        self.cfg.mode == Mode::Do && self.cfg.eyes.is_some() && snap.sparse() && !snap.bundle.eq_ignore_ascii_case("com.apple.calculator")
    }

    /// Busca algo en la imagen y lo toca. Pasa por las mismas reglas que cualquier otro paso.
    async fn find(&mut self, what: &str, snap: &Snapshot) -> Flow {
        let Some(eyes) = self.cfg.eyes.clone() else { return Flow::Replan };
        self.send(Event::Cursor { to: None, label: self.label("looking", "") });
        let (d, area, from) = (self.agent.desktop.clone(), snap.frame, Instant::now());
        let image = tokio::task::spawn_blocking(move || d.image(area)).await.ok().flatten();
        let Some(image) = image else {
            self.history.push(format!("looked for \"{}\": failed, no picture", clip(what, 50)));
            return Flow::Replan;
        };
        let at = tokio::select! {
            biased;
            _ = self.h.0.stop.cancelled() => return Flow::Replan,
            r = crate::probe::locate(&self.agent.client, &eyes, image, what) => r,
        };
        self.led.span("locate", from, None);
        let (x, y) = match at {
            Ok(Some(p)) => p,
            Ok(None) => {
                self.history.push(format!("looked for \"{}\": failed, not there", clip(what, 50)));
                return Flow::Replan;
            }
            Err(e) => return Flow::End { ok: false, text: self.trouble(&e) },
        };
        let mut s = snap.clone();
        let n = s.elements.iter().map(|e| e.n).max().unwrap_or(0) + 1;
        let rect = Rect { x: area.x + area.w * x - 12.0, y: area.y + area.h * y - 12.0, w: 24.0, h: 24.0 };
        s.elements.push(Element { n, at: 0, role: Role::Spot, name: clip(what, 80), value: None, rect, selected: false, focused: false, disabled: false });
        Box::pin(self.step(&Action::Click(n), Some(&s), false)).await
    }

    /// Un paso completo: permiso, cursor, acción y comprobación.
    async fn step(&mut self, a: &Action, snap: Option<&Snapshot>, direct: bool) -> Flow {
        if let (Action::Find(what), Some(s)) = (a, snap) {
            return self.find(what, s).await;
        }
        let target = |n: &u32| snap.and_then(|s| s.get(*n));
        let el: Option<&Element> = match a {
            Action::Click(n) | Action::Double(n) | Action::Point(n) => target(n),
            Action::Type { into, .. } => into.as_ref().and_then(target),
            _ => None,
        };
        let command = if let Action::Menu(n) = a { snap.and_then(|s| s.command(*n)) } else { None };
        if matches!(a, Action::Menu(_)) && command.is_none() {
            self.history.push("that command does not exist".into());
            return Flow::Replan;
        }
        if matches!(a, Action::Click(_) | Action::Double(_) | Action::Point(_) | Action::Type { into: Some(_), .. }) && el.is_none() {
            self.history.push("that number is not on the screen".into());
            return Flow::Replan;
        }
        let name = el.map(|e| e.name.as_str()).or(command.map(|c| c.name.as_str())).unwrap_or("");
        let label = match a {
            Action::Click(_) if el.is_some_and(|e| !matches!(e.role, Role::Button | Role::Link | Role::Menu)) => self.label("choosing", name),
            Action::Click(_) | Action::Menu(_) => self.label("clicking", name),
            Action::Double(_) => self.label("opening", name),
            Action::Type { .. } if name.is_empty() => self.label("typing", ""),
            Action::Type { .. } => self.label("typing_in", name),
            Action::Key(k) => self.label("key", &Chord::parse(k).map_or(k.clone(), |c| c.pretty())),
            Action::Open(x) => self.label("opening", x),
            Action::Quit(x) => self.label("closing", x),
            Action::Url(u) => match u.split_once("google.com/search?q=") {
                Some((_, q)) => self.label("searching", &unescape(q)),
                None => self.label("going", u.split("://").last().unwrap_or(u).trim_end_matches('/')),
            },
            Action::Scroll(_) | Action::Find(_) => self.label("scrolling", ""),
            Action::Volume(_) => self.label("volume", ""),
            Action::Point(_) => self.label("here", name),
        };

        if let Action::Point(_) = a {
            let e = el.expect("comprobado");
            self.led.mark("first_action");
            self.send(Event::Mark { at: e.rect, label });
            self.history.push(format!("showed the user {} \"{}\"", e.role.word(), clip(&e.name, 50)));
            // El usuario toca cuando quiere: se sigue recién ahí.
            let (d, stop) = (self.agent.desktop.clone(), self.h.0.stop.clone());
            let _ = tokio::task::spawn_blocking(move || d.await_user(&stop)).await;
            return Flow::Next;
        }

        // Sobre un texto propio: si ya dice eso no se repite, y una versión corregida reemplaza a la anterior.
        let fixed;
        let mut a = a;
        if let (Action::Type { text, into, enter, .. }, Some(e)) = (a, el)
            && e.role == Role::Textarea
        {
            let place = draft::place(e.value.as_deref().unwrap_or(""), &self.typed, text);
            if place == draft::Place::Same {
                return Flow::End { ok: true, text: self.label("done", "") };
            }
            fixed = Action::Type { text: text.clone(), into: *into, enter: *enter, over: place == draft::Place::Rewrite };
            a = &fixed;
        }
        let said = self.said();
        let mut plain = false;
        match check(a, snap, &Context { said: &said, blocked: &self.cfg.blocked, typed: &self.typed, direct }) {
            Verdict::Allow => plain = true,
            Verdict::BlockApp => {
                self.blocked = true;
                let app = snap.map_or("", |s| s.app.as_str());
                return Flow::End { ok: false, text: self.loc.ui("blocked_app", &[("app", app)]) };
            }
            Verdict::BlockPassword => {
                self.blocked = true;
                return Flow::End { ok: false, text: self.loc.ui("blocked_password", &[]) };
            }
            Verdict::Confirm(risk) => {
                self.send(Event::Cursor { to: el.map(|e| e.rect), label: self.label("waiting", "") });
                if let Some(f) = self.confirm(a, risk, name, snap).await {
                    return f;
                }
            }
        }

        if self.h.stopped() || self.h.phase() == Phase::Released {
            return Flow::Replan;
        }
        self.did.push(label.clone());
        self.send(Event::Cursor { to: el.map(|e| e.rect), label });
        if el.is_some() && !direct {
            let left = self.cfg.glide.saturating_sub(self.cursor_at.elapsed());
            tokio::time::sleep(left).await;
        }
        let token = self.h.action_token();
        // Último control antes de tocar: que nadie haya frenado ni tomado el control.
        if self.h.stopped() || self.h.phase() != Phase::Working {
            return Flow::Replan;
        }
        self.led.mark("first_action");
        let what = describe(a, el, name);
        let mut from = Instant::now();
        let o = self.act(a, snap, false, &token).await;
        let (failed, soft) = (o.failed, o.soft);
        if let Some(why) = failed {
            // Lo cortó una corrección o el usuario, no la app: no es una falla. Un texto puede haber quedado a medias.
            if token.is_cancelled() && (direct || !matches!(a, Action::Type { .. })) {
                return Flow::Replan;
            }
            if direct {
                return Flow::End {
                    ok: false,
                    text: match a {
                        Action::Open(x) | Action::Quit(x) => self.no_app(x),
                        _ => self.stuck(&why).1,
                    },
                };
            }
            if let Action::Open(x) = a
                && self.agent.desktop.find_app(x).is_none()
            {
                // Con las parecidas a la vista puede corregirse una vez. Si no hay, o insiste, se pregunta.
                let like = self.agent.desktop.similar(x);
                if like.is_empty() || self.history.iter().any(|h| h.contains(NOT_HERE)) {
                    return Flow::End { ok: false, text: self.no_app(x) };
                }
                self.history.push(format!("{what}: failed, {NOT_HERE}. Installed with a similar name: {}", like.join(", ")));
                return Flow::Replan;
            }
            self.history.push(format!("{what}: failed, {}", clip(&why, 80)));
            // Era justo lo que hacía falta para este pedido: probar otras opciones al azar es peor que avisar.
            if command.is_some_and(|c| !related(&self.request, std::iter::once((c.n, c.name.as_str()))).is_empty()) {
                return Flow::End { ok: false, text: self.loc.ui("err_off", &[("x", name)]) };
            }
            return Flow::Replan;
        }
        if let Action::Type { text, over, .. } = a {
            if *over {
                self.typed.pop();
            }
            self.typed.push(text.clone());
        }
        self.was = snap.filter(|_| command.is_some()).map(Snapshot::fingerprint);
        let quiet = matches!(a, Action::Volume(_));
        let cap = Duration::from_millis(if matches!(a, Action::Open(_) | Action::Url(_)) { 4000 } else { 1200 });
        // Una opción de menú suele cambiar la pantalla en dos tiempos: crea la carpeta y después deja escribir el nombre.
        let calm = Duration::from_millis(if matches!(a, Action::Menu(_)) { 240 } else { 80 });
        let mut changed = quiet || self.respond(a, from, calm, cap, &token).await;
        // La vía directa no hizo nada visible: una sola vez, con el mouse. Nunca en algo que pidió
        // confirmación ni en una casilla, donde tocar dos veces cambia el resultado.
        let twice_ok = plain && soft && el.is_some_and(|e| matches!(e.role, Role::Row | Role::File | Role::Link | Role::Tab | Role::Menu));
        if !changed && twice_ok && !token.is_cancelled() {
            from = Instant::now();
            if self.act(a, snap, true, &token).await.failed.is_none() {
                changed = self.respond(a, from, calm, cap, &token).await;
            }
        }
        self.history.push(format!("{what}: {}", if changed { "ok" } else { NO_EFFECT }));
        Flow::Next
    }

    async fn act(&mut self, a: &Action, snap: Option<&Snapshot>, real: bool, stop: &CancellationToken) -> Outcome {
        let from = Instant::now();
        let (d, a, s, stop) = (self.agent.desktop.clone(), a.clone(), snap.cloned(), stop.clone());
        let r = tokio::task::spawn_blocking(move || d.act(&a, s.as_ref(), real, &stop)).await;
        self.led.span("act", from, real.then(|| serde_json::json!({"mouse": true})));
        let fail = |e: String| Outcome { failed: Some(e), soft: false };
        match r {
            Ok(Ok(o)) => o,
            Ok(Err(e)) => fail(e.to_string()),
            Err(e) => fail(e.to_string()),
        }
    }

    /// Espera la respuesta de la app a una acción. Lo que falte para que se quede quieta corre en paralelo con el modelo.
    async fn respond(&mut self, a: &Action, since: Instant, calm: Duration, cap: Duration, stop: &CancellationToken) -> bool {
        if matches!(a, Action::Url(_)) {
            self.rest = None;
            return self.settle(since, calm, cap, stop).await;
        }
        self.rest = Some(Rest { since, calm, cap });
        self.stir(since, cap, stop).await
    }

    async fn stir(&mut self, since: Instant, cap: Duration, stop: &CancellationToken) -> bool {
        let (d, stop, from) = (self.agent.desktop.clone(), stop.clone(), Instant::now());
        let c = tokio::task::spawn_blocking(move || d.stir(since, cap, &stop)).await.unwrap_or(false);
        self.led.span("settle", from, None);
        c
    }

    async fn finish_rest(&mut self) {
        if let Some(r) = self.rest.take() {
            let token = self.h.action_token();
            self.settle(r.since, r.calm, r.cap, &token).await;
        }
    }

    /// Avisa si, mientras el modelo piensa, el contenido deja de ser el que se le mostró.
    fn watch(&self, rest: Rest, print: u64) -> impl Future<Output = bool> + use<> {
        let (d, hint, home) = (self.agent.desktop.clone(), self.request.clone(), self.home.clone());
        let stop = self.h.action_token().child_token();
        async move {
            // Si ya no hace falta mirar, el hilo termina solo.
            let _end = stop.clone().drop_guard();
            let same = move |mut s: Snapshot, hint: &str| {
                if home.as_ref() != Some(&s.bundle) {
                    prompt::trim(&mut s, hint);
                }
                s.fingerprint() == print
            };
            tokio::task::spawn_blocking(move || d.watch(&hint, rest, &stop, &|s| same(s, &hint))).await.unwrap_or(false)
        }
    }

    async fn settle(&mut self, since: Instant, calm: Duration, cap: Duration, stop: &CancellationToken) -> bool {
        let (d, stop, from) = (self.agent.desktop.clone(), stop.clone(), Instant::now());
        let c = tokio::task::spawn_blocking(move || d.settle(since, calm, cap, &stop)).await.unwrap_or(false);
        self.led.span("settle", from, None);
        c
    }

    /// `None` si el usuario dijo que sí. Cambiar el pedido cuenta como un no.
    async fn confirm(&mut self, a: &Action, risk: Risk, name: &str, snap: Option<&Snapshot>) -> Option<Flow> {
        self.confirm_id += 1;
        let id = self.confirm_id;
        let act = match a {
            Action::Key(k) => self.loc.ui("act_key", &[("x", &Chord::parse(k).map_or(k.clone(), |c| c.pretty()))]),
            Action::Type { text, .. } => self.loc.ui("act_type", &[("x", &clip(text, 200))]),
            Action::Url(u) => self.loc.ui("act_url", &[("x", &clip(u, 120))]),
            _ => self.loc.ui("act_click", &[("x", &clip(name, 80))]),
        };
        let app = snap.map_or("", |s| s.app.as_str());
        let detail = self.loc.ui("confirm_where", &[("action", &act), ("app", app)]);
        self.h.0.inbox.lock().unwrap().answer = None;
        // Si el usuario acaba de tomar el control, no se le pregunta nada.
        if ![Phase::Working, Phase::Guiding].into_iter().any(|p| self.h.pass(p, Phase::Confirming)) {
            return Some(Flow::Replan);
        }
        self.led.mark("confirm");
        self.send(Event::Confirm { id, risk, title: self.loc.ui(risk.ui_key(), &[]), detail: detail.clone() });
        let epoch = self.h.epoch();
        let yes = loop {
            let n = self.h.0.bump.notified();
            tokio::pin!(n);
            n.as_mut().enable();
            if let Some((i, y)) = self.h.0.inbox.lock().unwrap().answer.take()
                && i == id
            {
                break y;
            }
            if self.h.epoch() != epoch {
                break false;
            }
            n.await;
        };
        self.h.set(Phase::Working);
        self.confirmed.push((risk, detail, yes));
        if yes {
            return None;
        }
        self.history.push(format!("{}: the user said no", describe(a, None, name)));
        Some(if self.h.epoch() != epoch { Flow::Replan } else { Flow::End { ok: false, text: self.loc.ui("stopped", &[]) } })
    }
}

/// Desde cuándo se avisa que el modelo está tardando.
const SLOW: Duration = Duration::from_secs(5);
const NO_EFFECT: &str = "no visible effect";
const NOT_HERE: &str = "that app is not installed";

/// Una línea por paso: es todo lo que queda de los pasos anteriores.
/// Lo que contesta `work`, o nada si antes `moved` avisa que cambió la pantalla. Una respuesta que
/// llega antes de tiempo espera a que se termine de mirar.
async fn unless<T>(work: impl Future<Output = Result<T, Interrupt>>, moved: Option<impl Future<Output = bool>>) -> Option<Result<T, Interrupt>> {
    let Some(moved) = moved else { return Some(work.await) };
    tokio::pin!(work, moved);
    tokio::select! {
        biased;
        r = &mut work => match r {
            Err(e) => Some(Err(e)),
            ok => (!moved.await).then_some(ok),
        },
        m = &mut moved => if m { None } else { Some(work.await) },
    }
}

/// Después de estas acciones la pantalla puede pasar a ser otra, con los mismos nombres en otro lado.
fn leaves(a: &Action, snap: &Snapshot) -> bool {
    match a {
        Action::Click(n) => !snap.get(*n).is_some_and(|e| e.role.editable() || matches!(e.role, Role::File | Role::Row | Role::Checkbox)),
        Action::Type { enter, .. } => *enter,
        _ => true,
    }
}

fn describe(a: &Action, e: Option<&Element>, name: &str) -> String {
    let at = e.map_or(String::new(), |e| format!("{} \"{}\"", e.role.word(), clip(&e.name, 50).replace('"', "'")));
    match a {
        Action::Click(_) => format!("pressed {at}"),
        Action::Menu(_) => format!("ran \"{}\"", clip(name, 40)),
        Action::Double(_) => format!("opened {at}"),
        Action::Type { text, enter, .. } => format!("typed \"{}\" in {at}{}", clip(text, 60).replace('"', "'"), if *enter { " and pressed enter" } else { "" }),
        Action::Key(k) => format!("pressed {k}"),
        Action::Open(x) => format!("opened app {x}"),
        Action::Quit(x) => format!("closed app {x}"),
        Action::Url(u) => format!("opened {}", clip(u, 80)),
        Action::Scroll(d) => format!("scrolled {d:?}").to_lowercase(),
        Action::Point(_) => format!("showed {at}"),
        Action::Find(x) => format!("looked for \"{x}\""),
        Action::Volume(_) => "set the volume".into(),
    }
}

/// Pasa el número de un elemento de una lectura a la siguiente, si sigue siendo el mismo.
fn rebind(a: &Action, old: &Snapshot, new: &Snapshot) -> Option<Action> {
    let map = |n: u32| -> Option<u32> {
        let e = old.get(n)?;
        let d = |x: &Element| (x.rect.x - e.rect.x).abs() + (x.rect.y - e.rect.y).abs();
        new.elements.iter().filter(|x| x.role == e.role && x.name == e.name).min_by(|a, b| d(a).total_cmp(&d(b))).map(|x| x.n)
    };
    Some(match a {
        Action::Click(n) => Action::Click(map(*n)?),
        Action::Double(n) => Action::Double(map(*n)?),
        Action::Menu(n) => {
            let name = &old.command(*n)?.name;
            Action::Menu(new.commands.iter().find(|c| c.name == *name)?.n)
        }
        Action::Type { text, into: Some(n), enter, over } => Action::Type { text: text.clone(), into: Some(map(*n)?), enter: *enter, over: *over },
        x => x.clone(),
    })
}

fn unescape(q: &str) -> String {
    let b = q.replace('+', " ").into_bytes();
    let (mut out, mut i) = (Vec::with_capacity(b.len()), 0);
    while i < b.len() {
        let hex = (b[i] == b'%').then(|| b.get(i + 1..i + 3)).flatten().and_then(|h| u8::from_str_radix(std::str::from_utf8(h).ok()?, 16).ok());
        out.push(hex.unwrap_or(b[i]));
        i += if hex.is_some() { 3 } else { 1 };
    }
    String::from_utf8_lossy(&out).into_owned()
}
