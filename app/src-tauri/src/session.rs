//! Une la barra, el motor, el cursor y la guarda de entrada.

use crate::{
    keys,
    mind::{self, Mind},
    prefs::{Prefs, folder},
    providers,
    update::Updates,
    voice::{self, Voice},
};
use benteveo_core::{
    agent::{Agent, Config, Event, Handle, Phase, Ready, Report},
    context::Budget,
    i18n::locale,
    ledger,
    memory::Used,
    models::{Client, Model, PRUDENT_WINDOW, Server, Window},
    prompt,
    safety::Blocked,
    types::{Mode, Rect, Snapshot},
};
use benteveo_macos::{
    Mac, desktop,
    guard::{Guard, UserInput},
    input,
    overlay::Overlay,
    panel::Bar,
    voice::{Access, access},
};
use objc2::MainThreadMarker;
use serde::Serialize;
use serde_json::json;
use std::{
    cell::RefCell,
    collections::HashMap,
    sync::{
        Arc, Mutex, RwLock,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};
use tauri::{AppHandle, Emitter, Manager};

/// Tope de decisiones por pedido. Las vueltas en falso se cortan mucho antes.
const MAX_STEPS: usize = 30;

/// Lo que solo puede tocar el hilo principal.
pub struct Ui {
    pub bar: Bar,
    pub overlay: Overlay,
}
thread_local! {
    pub static UI: RefCell<Option<Ui>> = const { RefCell::new(None) };
}

pub fn on_main(app: &AppHandle, f: impl FnOnce(&Ui, MainThreadMarker) + Send + 'static) {
    let _ = app.run_on_main_thread(move || {
        let mtm = MainThreadMarker::new().expect("hilo principal");
        UI.with(|u| {
            if let Some(u) = &*u.borrow() {
                f(u, mtm);
            }
        });
    });
}

pub struct Session {
    pub mac: Arc<Mac>,
    pub agent: Arc<Agent>,
    pub prefs: RwLock<Prefs>,
    pub mind: Mind,
    pub voice: Voice,
    pub updates: Updates,
    /// La barra está a la vista.
    pub shown: AtomicBool,
    /// Lo último que hizo el usuario con Benteveo.
    pub active: Mutex<Instant>,
    pub handle: Mutex<Option<Handle>>,
    pub model: Mutex<Option<(Model, Window)>>,
    /// Lo que ofreció cada proveedor la última vez que se le preguntó.
    pub found: Mutex<HashMap<String, Vec<Model>>>,
    pub ready: Mutex<Option<(Instant, Snapshot)>>,
    guard: Mutex<Option<Guard>>,
    opened: Mutex<Option<Instant>>,
    bar: Mutex<Rect>,
    /// No se considera al usuario hasta este momento: recién apretó Enter.
    grace: Mutex<Instant>,
    /// En la prueba repetible nadie toca la compu.
    pub unattended: AtomicBool,
    searched: AtomicBool,
    pub acks: Mutex<Vec<f64>>,
    pub opens: Mutex<Vec<f64>>,
    pub stops: Mutex<Vec<f64>>,
    stopping: Mutex<Option<Instant>>,
    turn: AtomicU64,
}

#[derive(Serialize, Clone)]
pub struct Status {
    pub ax: bool,
    pub screen: bool,
    pub mic: Access,
    pub model: Option<String>,
    pub slot: Option<String>,
    /// Ya se buscó un modelo: si no hay ninguno, es que no hay.
    pub searched: bool,
    /// El modelo corre afuera: lo que hay en pantalla sale de esta compu.
    pub outside: Option<String>,
    /// El que ubica en la imagen corre afuera: recibe capturas aunque el que decide sea de esta compu.
    pub looks: Option<String>,
    /// Hay datos de la memoria que podrían ir a ese modelo.
    pub shares: bool,
    pub busy: bool,
    /// Salió esta versión y todavía no se avisó en la barra.
    pub news: Option<String>,
}

pub type State<'a> = tauri::State<'a, Session>;

impl Session {
    pub fn new() -> Session {
        let mac = Arc::new(Mac::new());
        Session {
            agent: Arc::new(Agent { desktop: mac.clone(), client: Arc::new(Client::new()), quiet: Default::default() }),
            mind: Mind::load(),
            voice: Voice::default(),
            updates: Updates::default(),
            shown: AtomicBool::new(false),
            active: Mutex::new(Instant::now()),
            mac,
            prefs: RwLock::new(Prefs::load()),
            handle: Mutex::default(),
            model: Mutex::default(),
            found: Mutex::default(),
            ready: Mutex::default(),
            guard: Mutex::default(),
            opened: Mutex::default(),
            bar: Mutex::default(),
            grace: Mutex::new(Instant::now()),
            unattended: AtomicBool::new(false),
            searched: AtomicBool::new(false),
            acks: Mutex::default(),
            opens: Mutex::default(),
            stops: Mutex::default(),
            stopping: Mutex::default(),
            turn: AtomicU64::new(0),
        }
    }

    pub fn client(&self) -> Arc<Client> {
        self.agent.client.clone()
    }

    pub fn current(&self) -> Option<Handle> {
        self.handle.lock().unwrap().clone().filter(|h| h.phase() != Phase::Ended)
    }

    pub fn status(&self) -> Status {
        let (ax, screen) = desktop::permissions();
        let m = self.model.lock().unwrap().as_ref().map(|m| m.0.clone());
        let outside = m.as_ref().filter(|m| !m.server.on_this_mac()).map(|m| providers::company(&m.server));
        Status {
            ax,
            screen,
            mic: access(),
            slot: m.as_ref().map(|m| m.slot()),
            model: m.map(|m| m.name),
            searched: self.searched.load(Ordering::Relaxed),
            shares: outside.is_some() && self.prefs.read().unwrap().memory.outside && !self.mind.empty(),
            outside,
            looks: self.prefs.read().unwrap().eyes.as_ref().filter(|m| !m.server.on_this_mac()).map(|m| providers::company(&m.server)),
            busy: self.current().is_some(),
            news: self.updates.news(self.prefs.read().unwrap().update_seen.as_deref()),
        }
    }

    /// Los modelos prendidos de los servidores que corren en esta compu.
    pub async fn local(&self) -> Vec<Model> {
        let p = self.prefs.read().unwrap().clone();
        let here: Vec<Server> = providers::servers(&p).into_iter().filter(Server::on_this_mac).collect();
        self.client().discover(&here).await.into_iter().filter(|m| m.server.on_this_mac() && !p.off.contains(&m.slot())).collect()
    }

    /// El mejor de los que hay acá, según lo que se midió y lo que mostró cada uno al probarlo.
    pub async fn best_local(&self) -> Option<Model> {
        let known = providers::trials();
        self.local().await.into_iter().min_by_key(|m| (known.get(&m.slot()).is_some_and(|t| t.right < 2), m.rank(), !m.loaded))
    }

    /// Un modelo por su `servidor|modelo`.
    pub async fn known(&self, slot: &str) -> Option<Model> {
        let base = slot.split_once('|')?.0;
        let find = |l: &[Model]| l.iter().find(|m| m.slot() == slot).cloned();
        let seen = self.found.lock().unwrap().get(base).and_then(|l| find(l));
        if let Some(mut m) = seen {
            m.server.key = keys::get(base);
            return Some(m);
        }
        let server = providers::servers(&self.prefs.read().unwrap()).into_iter().find(|s| s.base == base)?;
        find(&self.client().models(&server).await.ok()?)
    }

    pub fn blocked(&self) -> Blocked {
        self.prefs.read().unwrap().blocked()
    }

    /// El modelo elegido. Sin elección, el mejor de esta compu: uno de afuera nunca se usa solo.
    pub async fn resolve_model(&self) -> Option<(Model, Window)> {
        let r = self.find_model().await;
        self.searched.store(true, Ordering::Relaxed);
        r
    }

    async fn find_model(&self) -> Option<(Model, Window)> {
        let current = self.model.lock().unwrap().clone();
        if let Some((m, w)) = current {
            // Sin cargar todavía no se sabe su contexto: se vuelve a preguntar, sin cambiar de modelo.
            let w = if w.known { w } else { self.client().window(&m).await };
            *self.model.lock().unwrap() = Some((m.clone(), w));
            return Some((m, w));
        }
        let want = self.prefs.read().unwrap().model.clone();
        let m = match want {
            Some(mut m) if !m.server.on_this_mac() => {
                m.server.key = keys::get(&m.server.base);
                m
            }
            Some(w) => match self.local().await.into_iter().find(|m| m.slot() == w.slot()) {
                Some(m) => m,
                None => self.best_local().await?,
            },
            None => self.best_local().await?,
        };
        let w = self.client().window(&m).await;
        *self.model.lock().unwrap() = Some((m.clone(), w));
        Some((m, w))
    }

    /// El que busca en la imagen: el que eligió el usuario o, si sabe, el mismo que decide.
    fn eyes(&self, main: Option<&Model>) -> Option<Model> {
        if let Some(mut m) = self.prefs.read().unwrap().eyes.clone() {
            m.server.key = keys::get(&m.server.base);
            return Some(m);
        }
        main.filter(|m| providers::trials().get(&m.slot()).is_some_and(|t| t.skills.points)).cloned()
    }

    pub fn choose(&self, m: Model) {
        let mut p = self.prefs.write().unwrap();
        p.model = Some(m);
        let _ = p.save();
        *self.model.lock().unwrap() = None;
    }
}

/// Cambió algo de los modelos: la próxima vez se elige de nuevo.
pub fn forget_model(app: &AppHandle) {
    let a = app.clone();
    *a.state::<Session>().model.lock().unwrap() = None;
    tauri::async_runtime::spawn(async move {
        let s: State = a.state();
        s.resolve_model().await;
        let _ = a.emit("status", s.status());
    });
}

pub fn memory_gigas() -> u32 {
    (objc2_foundation::NSProcessInfo::processInfo().physicalMemory() / (1 << 30)) as u32
}

pub fn size(app: &AppHandle, above: f64, below: f64) {
    let a = app.clone();
    on_main(app, move |ui, mtm| {
        ui.bar.size(above, below);
        *a.state::<Session>().bar.lock().unwrap() = ui.bar.frame(mtm);
    });
    let a = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_millis(60)).await;
        on_main(&a, |ui, _| ui.bar.reshade());
    });
}

/// Carga el modelo y deja leída la parte fija del pedido.
pub async fn warm(app: &AppHandle) {
    let s: State = app.state();
    let Some((m, w)) = s.resolve_model().await else {
        let _ = app.emit("status", s.status());
        return;
    };
    let from = Instant::now();
    // La app y la pantalla quedan leídas mientras el usuario escribe. Solo si el modelo corre acá:
    // a un servicio de afuera no se le manda nada hasta que haya un pedido.
    let seen = s.ready.lock().unwrap().as_ref().map(|x| x.1.clone()).filter(|x| m.server.on_this_mac() && !s.blocked().covers(x));
    let c = s.client();
    let system = prompt::system(Mode::Do);
    let head = |w: Window| match (&seen, Budget::new(w, c.density(&m), system.len(), 0)) {
        (Some(x), Some(b)) => {
            let mut x = x.clone();
            prompt::fit(&mut x, &b);
            prompt::opening(&x, b.screen)
        }
        _ => "APP:".into(),
    };
    // Si está terminando de aprender algo, espera: son décimas y competir sale más caro.
    drop(s.agent.quiet.lock().await);
    let first = head(w);
    let mut r = c.warm(&m, &system, &first).await;
    if !w.known && r.is_ok() {
        // Recién cargado ya puede decir su contexto real, y con eso cambia cuánto entra.
        let w = c.window(&m).await;
        *s.model.lock().unwrap() = Some((m.clone(), w));
        let again = head(w);
        if again != first && s.current().is_none() {
            r = c.warm(&m, &system, &again).await;
        }
    }
    let _ = app.emit("status", s.status());
    log(json!({"kind": "warm", "model": m.id, "ms": from.elapsed().as_millis() as u64, "ok": r.is_ok(), "error": r.err().map(|e| format!("{e:#}"))}));
}

/// Tiempos y acciones, solo en esta compu. Sin textos escritos ni contenido de la pantalla.
pub fn log(v: serde_json::Value) {
    let _ = ledger::append(&folder().join("log/actions.jsonl"), &v);
}

pub fn now_ms() -> f64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64() * 1000.0)
}

/// El atajo: abre, cierra o, si está trabajando, frena.
pub fn toggle(app: &AppHandle) {
    let s: State = app.state();
    if s.current().is_some() {
        return stop(app);
    }
    let app2 = app.clone();
    on_main(app, move |ui, mtm| if ui.bar.visible() { close_on(&app2, ui, false) } else { open_on(&app2, ui, mtm) });
}

pub fn open(app: &AppHandle) {
    let a = app.clone();
    on_main(app, move |ui, mtm| open_on(&a, ui, mtm));
}

fn open_on(app: &AppHandle, ui: &Ui, mtm: MainThreadMarker) {
    let s: State = app.state();
    let t0 = Instant::now();
    *s.opened.lock().unwrap() = Some(t0);
    *s.active.lock().unwrap() = t0;
    s.shown.store(true, Ordering::Relaxed);
    benteveo_macos::desktop::give_back();
    ui.bar.place(mtm);
    ui.bar.show();
    let a = app.clone();
    ui.bar.on_outside(move || touched_outside(&a));
    *s.bar.lock().unwrap() = ui.bar.frame(mtm);
    let _ = app.emit("open", s.status());
    if s.prefs.read().unwrap().voice.open && access() == Access::Yes {
        let a = app.clone();
        tauri::async_runtime::spawn(async move { voice::listen(&a, true, false).await });
    }
    // Mientras el usuario escribe: mirar, leer la pantalla y cargar el modelo.
    let a = app.clone();
    tauri::async_runtime::spawn(async move { prepare(&a).await });
}

/// Lo que pasa mientras el usuario escribe: leer la pantalla y dejar el modelo listo.
pub async fn prepare(app: &AppHandle) {
    let a = app.clone();
    let _ = tokio::task::spawn_blocking(move || {
        let s: State = a.state();
        if let Err(e) = s.mac.eye.start(s.blocked()) {
            log(json!({"kind": "eye", "error": e.to_string()}));
        }
        read_ahead(&s);
        let _ = a.emit("status", s.status());
    })
    .await;
    warm(app).await;
}

fn read_ahead(s: &Session) {
    use benteveo_core::agent::Desktop;
    let r = s.mac.observe("").ok().map(|x| (Instant::now(), x));
    *s.ready.lock().unwrap() = r;
}

/// La barra ya se ve: se guarda cuánto tardó.
pub fn painted(app: &AppHandle) {
    let s: State = app.state();
    if let Some(t) = s.opened.lock().unwrap().take() {
        let ms = t.elapsed().as_secs_f64() * 1000.0;
        s.opens.lock().unwrap().push(ms);
        log(json!({"kind": "open", "ms": ms.round()}));
    }
}

pub fn close(app: &AppHandle) {
    let a = app.clone();
    on_main(app, move |ui, _| close_on(&a, ui, false));
}

/// Tocó otra cosa: la barra se va y lo que estaba escribiendo queda para cuando vuelva.
/// Con una tarea en curso no se cierra: ahí tocar afuera es tomar el control.
pub fn touched_outside(app: &AppHandle) {
    let s: State = app.state();
    if s.current().is_none() && !s.voice.asking.load(Ordering::Relaxed) {
        let a = app.clone();
        on_main(app, move |ui, _| close_on(&a, ui, true));
    }
}

/// Cerrada la barra, no se mira ni se escucha nada.
fn close_on(app: &AppHandle, ui: &Ui, keep_draft: bool) {
    let s: State = app.state();
    ui.bar.hide();
    ui.overlay.hide();
    s.shown.store(false, Ordering::Relaxed);
    voice::rest(app);
    *s.ready.lock().unwrap() = None;
    let (mac, client) = (s.mac.clone(), s.client());
    std::thread::spawn(move || mac.eye.stop());
    tauri::async_runtime::spawn(async move { client.rest().await });
    let _ = app.emit("closed", keep_draft);
}

pub fn stop(app: &AppHandle) {
    let s: State = app.state();
    if let Some(h) = s.current() {
        *s.stopping.lock().unwrap() = Some(Instant::now());
        h.stop();
    }
    voice::hush(app);
}

/// Lo que hizo el usuario con sus manos mientras Benteveo trabaja.
fn on_user(app: &AppHandle, i: UserInput) {
    let s: State = app.state();
    let Some(h) = s.current() else { return };
    if i == UserInput::EscapeTwice {
        return stop(app);
    }
    if s.unattended.load(Ordering::Relaxed) || Instant::now() < *s.grace.lock().unwrap() {
        return;
    }
    if let UserInput::Click { x, y } = i {
        let b = *s.bar.lock().unwrap();
        if x >= b.x && y >= b.y && x < b.x + b.w && y < b.y + b.h {
            return;
        }
    }
    match h.phase() {
        Phase::Working => {
            h.release();
        }
        Phase::Guiding if matches!(i, UserInput::Click { .. } | UserInput::Key) => s.mac.user_acted(),
        _ => {}
    }
}

/// Un pedido nuevo o, si ya hay uno en curso, una corrección.
pub fn ask(app: &AppHandle, text: String, mode: Mode, sent: f64) {
    let s: State = app.state();
    let t0 = Instant::now() - Duration::from_secs_f64(((now_ms() - sent) / 1000.0).clamp(0.0, 2.0));
    if let Some(h) = s.current() {
        *s.grace.lock().unwrap() = Instant::now() + Duration::from_millis(350);
        on_main(app, |ui, _| ui.bar.yield_keyboard());
        return h.correct(&text);
    }
    let a = app.clone();
    tauri::async_runtime::spawn(async move { run(&a, text, mode, t0, |_, _| ()).await });
}

/// Una tarea de punta a punta. `watch` ve los eventos (lo usa la prueba repetible).
pub async fn run(app: &AppHandle, text: String, mode: Mode, t0: Instant, watch: impl Fn(&Handle, &Event) + Send + 'static) -> Report {
    let s: State<'_> = app.state();
    *s.active.lock().unwrap() = Instant::now();
    if let Some((ok, text)) = mind::direct(&s, &text) {
        let (h, e) = (Handle::default(), Event::End { ok, stopped: false, text: text.clone() });
        watch(&h, &e);
        voice::follow(app, &e);
        let _ = app.emit("agent", &e);
        let _ = app.emit("memory", ());
        return Report { ok, text, total_ms: t0.elapsed().as_secs_f64() * 1000.0, ..Default::default() };
    }
    let h = Handle::default();
    *s.handle.lock().unwrap() = Some(h.clone());
    *s.grace.lock().unwrap() = Instant::now() + Duration::from_millis(350);
    let turn = s.turn.fetch_add(1, Ordering::AcqRel) + 1;

    let p = input::pointer();
    let a = app.clone();
    let first = locale(&s.prefs.read().unwrap().ui_lang()).label("thinking", "");
    on_main(app, move |ui, _| {
        ui.bar.yield_keyboard();
        ui.overlay.show(p.x, p.y, &first);
        let ms = t0.elapsed().as_secs_f64() * 1000.0;
        a.state::<Session>().acks.lock().unwrap().push(ms);
    });
    {
        let mut g = s.guard.lock().unwrap();
        if g.is_none() {
            let a = app.clone();
            *g = Guard::start(move |i| on_user(&a, i));
        }
        if let Some(g) = &*g {
            g.enable(true);
        }
    }
    if !s.mac.eye.watching() {
        let a = app.clone();
        std::thread::spawn(move || {
            let s: State = a.state();
            s.mac.eye.start(s.blocked())
        });
    }
    let (model, window) = match s.resolve_model().await {
        Some((m, w)) => (Some(m), w),
        None => (None, Window { tokens: PRUDENT_WINDOW, known: false }),
    };
    let (ui_lang, glide, share) = {
        let p = s.prefs.read().unwrap();
        (s.mind.usual_lang().unwrap_or_else(|| p.ui_lang()), Duration::from_millis(p.pace.glide_ms()), p.memory.outside)
    };
    // Lo que se sabe del usuario y viene al caso. Afuera, solo si él quiere.
    let about = match &model {
        Some(m) if m.server.on_this_mac() || share => Budget::new(window, s.agent.client.density(m), prompt::system(mode).len(), text.len()).map_or(vec![], |b| s.mind.recall(&text, b.memory)),
        _ => vec![],
    };
    let apps: Vec<(String, String)> = s.mac.installed().into_iter().map(|a| (a.name, a.bundle)).collect();
    s.mac.prefer_browser(s.mind.browser(&text, &apps));
    s.mac.prefer_apps(s.mind.favorites(&apps));
    let id = model.as_ref().map(|m| m.name.clone());
    let eyes = s.eyes(model.as_ref());
    let cfg = Config { model, eyes, window, ui_lang, about, plain: s.mind.expand(&text), blocked: s.blocked(), mode, max_steps: MAX_STEPS, glide };
    let front = s.ready.lock().unwrap().as_ref().filter(|x| !cfg.blocked.covers(&x.1)).map(|x| Used { bundle: x.1.bundle.clone(), name: x.1.app.clone() });
    let ready = s.ready.lock().unwrap().take().map(|(at, screen)| Ready {
        // Si la pantalla cambió desde entonces, sirve de base y solo se lee qué cambió.
        current: at.elapsed() < Duration::from_secs(8) && s.mac.eye.watching() && s.mac.eye.last_change(screen.frame).is_none_or(|c| c < at),
        screen,
    });

    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<Event>();
    let (a, hh) = (app.clone(), h.clone());
    let show = tauri::async_runtime::spawn(async move {
        while let Some(e) = rx.recv().await {
            watch(&hh, &e);
            draw(&a, &e);
            voice::follow(&a, &e);
            let _ = a.emit("agent", &e);
        }
    });
    let r = s.agent.run(&text, &cfg, &h, &tx, t0, ready).await;
    drop(tx);
    // Cuánto pasó desde que se pidió frenar hasta que ya no queda nada en marcha.
    let stop_ms = s.stopping.lock().unwrap().take().filter(|_| r.stopped).map(|t| t.elapsed().as_secs_f64() * 1000.0);
    s.stops.lock().unwrap().extend(stop_ms);
    let _ = show.await;
    if let Some(g) = &*s.guard.lock().unwrap() {
        g.enable(false);
    }
    log(json!({
        "kind": "task", "at": now_ms() as u64, "model": id, "ok": r.ok, "stopped": r.stopped, "steps": r.steps.iter().map(|x| no_text(x)).collect::<Vec<_>>(),
        "did": r.did, "confirmed": r.confirmed.iter().map(|c| (c.0, c.2)).collect::<Vec<_>>(), "stop_ms": stop_ms, "first_action_ms": r.first_action_ms, "total_ms": r.total_ms, "spans": r.spans,
    }));
    *s.active.lock().unwrap() = Instant::now();
    mind::after(&s, &text, &r, front);
    // El cursor se va solo, salvo que ya haya empezado otra cosa.
    let a = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_millis(900)).await;
        if a.state::<Session>().turn.load(Ordering::Acquire) == turn {
            on_main(&a, |ui, _| ui.overlay.hide());
        }
    });
    r
}

/// En el registro queda qué hizo, no lo que escribió.
fn no_text(step: &str) -> String {
    match step.strip_prefix("typed \"").and_then(|r| r.split_once("\" in ")) {
        Some((t, rest)) => format!("typed {} characters in {rest}", t.chars().count()),
        None => step.to_string(),
    }
}

fn draw(app: &AppHandle, e: &Event) {
    let e = e.clone();
    on_main(app, move |ui, _| match e {
        Event::Ack { label } => ui.overlay.label(&label),
        Event::Cursor { to: Some(r), label } => ui.overlay.go(r, &label),
        Event::Cursor { to: None, label } => ui.overlay.label(&label),
        Event::Mark { at, label } => ui.overlay.mark(at, &label),
        Event::End { text, .. } => {
            ui.overlay.unmark();
            ui.overlay.label(if text.chars().count() > 40 { "" } else { &text });
        }
        Event::Released { .. } => ui.overlay.label(""),
        _ => {}
    });
}
