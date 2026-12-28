//! La memoria en uso: qué entra en cada pedido, qué se aprende al terminar y qué ve el usuario.
//! Queda en `memory.json`, solo en esta compu. Lo que falta aprender no se escribe en el disco.

use crate::{
    prefs::{self, folder},
    session::{Session, State, log},
};
use benteveo_core::{
    agent::Report,
    i18n::{Locale, detect, locale},
    memory::{self, Book, Fact, Phrase, Used},
    models::Model,
    safety::aimed_at_ai,
    text::{clip, normalize},
};
use objc2::MainThreadMarker;
use objc2_app_kit::{NSModalResponseOK, NSSavePanel};
use objc2_foundation::NSString;
use serde::Serialize;
use serde_json::json;
use std::{
    collections::VecDeque,
    sync::{
        Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    time::{Duration, Instant},
};
use tauri::{AppHandle, Emitter, Manager};
use tokio::sync::Notify;

/// Con la barra abierta, cuánto tiene que pasar sin novedades para ponerse a aprender.
const CALM: Duration = Duration::from_secs(12);
/// Más que esto sin aprender ya no vale la pena.
const PENDING: usize = 24;

struct Lesson {
    phrase: Phrase,
    /// Lo que ya se anotó tal cual, si el usuario pidió que se lo recuerde.
    draft: Option<u32>,
}

pub struct Mind {
    book: Mutex<Book>,
    lessons: Mutex<VecDeque<Lesson>>,
    wake: Notify,
    /// Cuántas frases faltan, contando la que se está mirando.
    left: AtomicUsize,
    /// Cuántas veces se empezó de cero: lo que se estaba aprendiendo de antes ya no se anota.
    era: AtomicUsize,
    /// En la prueba repetible no se aprende ni se usa nada.
    pub asleep: AtomicBool,
}

pub fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

impl Mind {
    pub fn load() -> Mind {
        Mind { book: Mutex::new(prefs::read("memory.json")), lessons: Mutex::default(), wake: Notify::new(), left: AtomicUsize::new(0), era: AtomicUsize::new(0), asleep: AtomicBool::new(false) }
    }

    /// Mira o cambia la memoria. Los cambios quedan guardados al salir.
    fn change<R>(&self, f: impl FnOnce(&mut Book) -> R) -> R {
        let mut b = self.book.lock().unwrap();
        let r = f(&mut b);
        b.tidy(now());
        if let Err(e) = prefs::write("memory.json", &*b) {
            log(json!({"kind": "memory", "error": e.to_string()}));
        }
        r
    }

    /// Lo que viene al caso para este pedido.
    pub fn recall(&self, request: &str, cap: usize) -> Vec<String> {
        if self.asleep.load(Ordering::Relaxed) { vec![] } else { memory::lines(&self.book.lock().unwrap().pick(request, cap)) }
    }

    pub fn expand(&self, request: &str) -> Option<String> {
        if self.asleep.load(Ordering::Relaxed) { None } else { self.book.lock().unwrap().expand(request) }
    }

    pub fn usual_lang(&self) -> Option<String> {
        if self.asleep.load(Ordering::Relaxed) {
            return None;
        }
        self.book.lock().unwrap().usual_lang().map(str::to_string)
    }

    pub fn empty(&self) -> bool {
        self.book.lock().unwrap().facts.is_empty()
    }

    /// Qué app usa para cada tema: música, notas, correo.
    pub fn favorites(&self, apps: &[(String, String)]) -> std::collections::BTreeMap<String, String> {
        if self.asleep.load(Ordering::Relaxed) { Default::default() } else { self.book.lock().unwrap().favorites(apps) }
    }

    /// El navegador que prefiere, salvo que el pedido nombre uno.
    pub fn browser(&self, request: &str, apps: &[(String, String)]) -> Option<String> {
        if self.asleep.load(Ordering::Relaxed) {
            return None;
        }
        let id = self.book.lock().unwrap().browser(apps)?.to_string();
        let r = normalize(request);
        let names = ["safari", "chrome", "firefox", "edge", "brave", "arc", "opera", "vivaldi"];
        (!r.split(|c: char| !c.is_alphanumeric()).any(|w| names.contains(&w))).then_some(id)
    }

    fn push(&self, l: Lesson) {
        let mut q = self.lessons.lock().unwrap();
        if q.len() < PENDING {
            q.push_back(l);
            self.left.fetch_add(1, Ordering::AcqRel);
            self.wake.notify_one();
        }
    }

    /// Empieza de cero: también se olvida lo que estaba por aprender.
    pub fn forget(&self) {
        let gone = self.lessons.lock().unwrap().drain(..).count();
        self.left.fetch_sub(gone, Ordering::AcqRel);
        self.change(|b| {
            self.era.fetch_add(1, Ordering::AcqRel);
            *b = Book::default();
        });
        let _ = std::fs::remove_file(folder().join("memory.json"));
    }

    pub fn learning(&self) -> bool {
        self.left.load(Ordering::Acquire) > 0
    }
}

/// «Acordate de que…» y «olvidate de que…» se contestan al momento, sin tocar la pantalla.
pub fn direct(s: &Session, request: &str) -> Option<(bool, String)> {
    if s.mind.asleep.load(Ordering::Relaxed) {
        return None;
    }
    let (ui_lang, learn) = {
        let p = s.prefs.read().unwrap();
        (p.ui_lang(), p.memory.learn)
    };
    let l = detect(request, &s.mind.usual_lang().unwrap_or(ui_lang));
    if let Some(p) = memory::told(request) {
        if !learn {
            return Some((false, l.ui("mem_paused", &[])));
        }
        if memory::secret(&p.text) {
            return Some((false, l.ui("mem_secret", &[])));
        }
        if aimed_at_ai(&p.text) {
            return None;
        }
        let id = s.mind.change(|b| {
            let id = b.put(memory::plain(&p), now());
            b.settle(id);
            id
        });
        let text = l.ui("mem_noted", &[("x", &p.text)]);
        s.mind.push(Lesson { phrase: p, draft: Some(id) });
        return Some((true, text));
    }
    let what = memory::untold(request)?;
    let gone = s.mind.change(|b| {
        let f = b.matching(what)?.clone();
        b.remove(f.id);
        Some(f)
    });
    match gone {
        Some(f) => Some((true, l.ui("mem_forgot", &[("x", &f.text)]))),
        // Una frase larga puede ser otra cosa: que la mire el modelo.
        None => (what.split_whitespace().count() < 7).then(|| (false, l.ui("mem_unknown", &[]))),
    }
}

/// Terminó un pedido: cuenta lo que se repite y deja para después lo que hay que pensar.
/// Solo mira lo que escribió el usuario, nunca lo que había en la pantalla.
pub fn after(s: &Session, request: &str, r: &Report, front: Option<Used>) {
    if s.mind.asleep.load(Ordering::Relaxed) || !s.prefs.read().unwrap().memory.learn {
        return;
    }
    let l: &Locale = locale(&s.prefs.read().unwrap().ui_lang());
    let mut used: Vec<Used> = front.into_iter().collect();
    // Las que se abrieron porque las nombró.
    let norm = normalize(request);
    for x in r.steps.iter().filter_map(|x| x.strip_prefix("opened app ")?.strip_suffix(": ok")) {
        use benteveo_core::fast::Apps;
        if let Some(a) = s.mac.find_app(x).filter(|a| r.steps.len() == 1 || norm.contains(&normalize(x)) || norm.contains(&normalize(&a.name))) {
            used.retain(|u| u.bundle != a.bundle);
            used.push(Used { bundle: a.bundle, name: a.name });
        }
    }
    let apps: Vec<(String, String)> = s.mac.installed().into_iter().map(|a| (a.name, a.bundle)).collect();
    s.mind.change(|b| {
        // Lo que frenó o no salió no cuenta como costumbre.
        if r.ok && !r.stopped {
            b.count(request, r.lang, &used, l, now());
        }
        for x in r.corrections.iter().filter_map(|c| memory::hinted(request, c, &apps)) {
            let id = b.put(x, now());
            b.settle(id);
        }
    });
    // La app que nombró al corregir ya quedó anotada recién.
    for phrase in memory::phrases(request, &r.corrections).into_iter().filter(|p| p.said || p.fixes.is_none() || memory::hinted(request, &p.text, &apps).is_none()) {
        s.mind.push(Lesson { phrase, draft: None });
    }
}

/// Aprende en segundo plano, de a una frase y solo cuando nadie está usando el modelo.
pub async fn study(app: AppHandle) {
    let s: State = app.state();
    loop {
        s.mind.wake.notified().await;
        let (from, mut kept, mut seen, mut ms) = (Instant::now(), 0, 0, 0);
        loop {
            idle(&s).await;
            let era = s.mind.era.load(Ordering::Acquire);
            let Some(l) = s.mind.lessons.lock().unwrap().pop_front() else { break };
            let t = Instant::now();
            kept += learn(&app, l, era).await as usize;
            ms += t.elapsed().as_millis() as u64;
            seen += 1;
            s.mind.left.fetch_sub(1, Ordering::AcqRel);
        }
        if seen > 0 {
            log(json!({"kind": "learn", "phrases": seen, "kept": kept, "ms": ms, "waited_ms": from.elapsed().as_millis() as u64 - ms}));
            let _ = app.emit("memory", ());
            if !s.shown.load(Ordering::Relaxed) {
                s.client().rest().await;
            }
        }
    }
}

async fn idle(s: &Session) {
    while s.current().is_some() || (s.shown.load(Ordering::Relaxed) && s.active.lock().unwrap().elapsed() < CALM) {
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
}

/// Con qué modelo aprender. A uno de afuera no se le manda nada si el usuario no quiere.
async fn teacher(s: &Session) -> Option<Model> {
    let m = s.resolve_model().await?.0;
    (m.server.on_this_mac() || s.prefs.read().unwrap().memory.outside).then_some(m)
}

async fn learn(app: &AppHandle, l: Lesson, era: usize) -> bool {
    let s: State = app.state();
    let Some(m) = teacher(&s).await else { return l.draft.is_some() };
    let c = s.client();
    let fresh = {
        let _quiet = s.agent.quiet.lock().await;
        match memory::distill(&c, &m, &l.phrase).await {
            Ok(Some(x)) => x,
            Ok(None) => return false,
            Err(e) => {
                log(json!({"kind": "learn", "error": format!("{e:#}")}));
                return l.draft.is_some();
            }
        }
    };
    // Mientras tanto el usuario pudo pausar o borrar.
    if !s.prefs.read().unwrap().memory.learn {
        return false;
    }
    let id = s.mind.change(|b| {
        if s.mind.era.load(Ordering::Acquire) != era {
            return None;
        }
        let id = match l.draft {
            Some(id) => b.refine(id, fresh).then_some(id),
            None => Some(b.put(fresh, now())),
        };
        id.inspect(|id| b.settle(*id))
    });
    let Some(id) = id else { return false };
    // Los que hablan de lo mismo pueden valer a la vez: eso lo decide el modelo.
    let rivals = s.mind.book.lock().unwrap().rivals(id);
    for r in rivals.into_iter().take(3) {
        idle(&s).await;
        let _quiet = s.agent.quiet.lock().await;
        if memory::both(&c, &m, &r.old, &r.new).await.is_ok_and(|both| !both) {
            s.mind.change(|b| b.replace(id, r.id));
        }
    }
    true
}

#[derive(Serialize)]
pub struct Row {
    #[serde(flatten)]
    fact: Fact,
    sure: bool,
}

/// Todo lo que se sabe, de lo último a lo primero.
fn rows(s: &Session) -> Vec<Row> {
    let b = s.mind.book.lock().unwrap();
    let mut l: Vec<Row> = b.facts.iter().map(|f| Row { sure: f.sure(), fact: f.clone() }).collect();
    l.sort_by_key(|r| std::cmp::Reverse((r.fact.last, r.fact.id)));
    l
}

#[tauri::command]
pub fn memory_list(s: State) -> Vec<Row> {
    rows(&s)
}

/// Escribe un dato nuevo o cambia uno.
#[tauri::command]
pub fn memory_write(s: State, id: Option<u32>, text: String) -> Result<Vec<Row>, &'static str> {
    s.mind.change(|b| b.write(id, &clip(text.trim(), 160), now()))?;
    Ok(rows(&s))
}

#[tauri::command]
pub fn memory_confirm(s: State, id: u32) -> Vec<Row> {
    s.mind.change(|b| b.confirm(id, now()));
    rows(&s)
}

#[tauri::command]
pub fn memory_remove(s: State, id: u32) -> Vec<Row> {
    s.mind.change(|b| b.remove(id));
    rows(&s)
}

#[tauri::command]
pub fn memory_clear(s: State) -> Vec<Row> {
    s.mind.forget();
    rows(&s)
}

/// Guarda una copia donde elija el usuario. Devuelve si la guardó.
#[tauri::command]
pub async fn memory_export(app: AppHandle, s: State<'_>) -> Result<bool, &'static str> {
    let l = locale(&s.prefs.read().unwrap().ui_lang());
    let name = l.ui("mem_export_file", &[]);
    let (tx, rx) = tokio::sync::oneshot::channel();
    let _ = app.run_on_main_thread(move || {
        let mtm = MainThreadMarker::new().expect("hilo principal");
        let p = NSSavePanel::savePanel(mtm);
        p.setNameFieldStringValue(&NSString::from_str(&format!("{name}.json")));
        let path = if p.runModal() == NSModalResponseOK { p.URL().and_then(|u| u.path()).map(|p| p.to_string()) } else { None };
        let _ = tx.send(path);
    });
    let Some(path) = rx.await.ok().flatten() else { return Ok(false) };
    let v = serde_json::to_vec_pretty(&json!({"app": "Benteveo", "version": env!("CARGO_PKG_VERSION"), "exported": now(), "facts": rows(&s)})).map_err(|_| "save_failed")?;
    std::fs::write(path, v).map_err(|_| "save_failed")?;
    Ok(true)
}
