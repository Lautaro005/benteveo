//! Lo que el motor necesita de macOS: leer la ventana, actuar y notar cuándo cambió algo.

use crate::{
    apps::Index,
    audio,
    ax::{Ax, Walk},
    eye::{self, Eye},
    input::{self, Keymap},
    menus::Menus,
};
use anyhow::{Result, anyhow};
use benteveo_core::{
    agent::{Desktop, Outcome, Rest},
    fast::Apps,
    keys::Chord,
    text::{clip, normalize},
    types::{Action, AppRef, Element, Rect, Role, Scroll, Snapshot},
};
use objc2::rc::{Retained, autoreleasepool};
use objc2_app_kit::{NSApplicationActivationOptions, NSApplicationActivationPolicy, NSRunningApplication, NSWorkspace, NSWorkspaceOpenConfiguration};
use objc2_application_services::AXIsProcessTrusted;
use objc2_core_graphics::{CGDisplayBounds, CGEventFlags, CGMainDisplayID};
use objc2_foundation::{NSArray, NSString, NSURL, ns_string};
use std::{
    collections::{BTreeMap, HashMap, HashSet, VecDeque},
    hash::{Hash, Hasher},
    sync::{
        Arc, Mutex, RwLock,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};
use tokio_util::sync::CancellationToken;

/// Referencias vivas de una lectura.
struct Refs {
    id: u64,
    pid: i32,
    items: Vec<Ax>,
    scroll: Option<Ax>,
    web: Option<Ax>,
    menus: Arc<Menus>,
}

type Shield = Arc<dyn Fn(bool) + Send + Sync>;

pub struct Mac {
    pub eye: Eye,
    apps: RwLock<Index>,
    keys: Mutex<Keymap>,
    refs: Mutex<VecDeque<Arc<Refs>>>,
    next: AtomicU64,
    /// Señas de la pantalla justo antes de actuar.
    before: Mutex<Option<u64>>,
    nudged: Mutex<HashSet<i32>>,
    menus: Mutex<HashMap<i32, (Instant, Arc<Menus>)>>,
    user: AtomicU64,
    /// El navegador donde el usuario prefiere abrir las páginas.
    browser: Mutex<Option<String>>,
    /// Qué app usa para cada tema.
    favorites: Mutex<BTreeMap<String, String>>,
    /// Hace que la barra deje pasar los clics propios.
    shield: RwLock<Option<Shield>>,
}

/// Navegadores que arman el árbol recién cuando alguien lo pide.
const CHROMIUM: &[&str] = &["com.google.chrome", "com.brave.browser", "com.microsoft.edgemac", "com.vivaldi", "com.operasoftware", "company.thebrowser", "org.chromium"];

pub fn trusted() -> bool {
    unsafe { AXIsProcessTrusted() }
}

/// Pide el permiso de Accesibilidad con el aviso del sistema.
pub fn ask_trust() -> bool {
    use objc2_application_services::{AXIsProcessTrustedWithOptions, kAXTrustedCheckOptionPrompt};
    use objc2_core_foundation::{CFBoolean, CFDictionary, CFString};
    // SAFETY: es la clave que documenta el sistema, con un booleano.
    unsafe {
        let o = CFDictionary::<CFString, CFBoolean>::from_slices(&[kAXTrustedCheckOptionPrompt], &[CFBoolean::new(true)]);
        AXIsProcessTrustedWithOptions(Some(&*(&*o as *const CFDictionary<CFString, CFBoolean>).cast()))
    }
}

/// La app en la que está el usuario. Nunca Benteveo: al recién abrirse puede quedar ella adelante,
/// y leerse a sí misma por accesibilidad desde otro hilo la cierra.
fn front() -> Option<Retained<NSRunningApplication>> {
    let me = std::process::id() as i32;
    let w = NSWorkspace::sharedWorkspace();
    let other = |a: &Retained<NSRunningApplication>| a.processIdentifier() != me;
    w.frontmostApplication().filter(other).or_else(|| w.menuBarOwningApplication().filter(other)).or_else(behind)
}

/// Con una ventana de Benteveo adelante, la app que sigue atrás. Si no hay ninguna, el Finder.
fn behind() -> Option<Retained<NSRunningApplication>> {
    let me = std::process::id() as i32;
    let regular = |a: &Retained<NSRunningApplication>| a.activationPolicy() == NSApplicationActivationPolicy::Regular;
    windows()
        .into_iter()
        .filter(|(p, _, w, h)| *p != me && *w > 100.0 && *h > 100.0)
        .find_map(|(p, ..)| NSRunningApplication::runningApplicationWithProcessIdentifier(p).filter(regular))
        .or_else(|| NSRunningApplication::runningApplicationsWithBundleIdentifier(ns_string!("com.apple.finder")).firstObject())
}

/// Si Benteveo quedó adelante, le devuelve el lugar a la app donde estaba el usuario.
pub fn give_back() {
    let me = NSRunningApplication::currentApplication();
    let main = objc2::MainThreadMarker::new().is_some();
    if let Some(a) = front().filter(|a| me.isActive() || (!main && !a.isActive())) {
        a.activateFromApplication_options(&me, NSApplicationActivationOptions::empty());
        if !main {
            // El sistema puede no hacerle caso a una app que no está activa. Por accesibilidad sí.
            Ax::app(a.processIdentifier()).set_flag("AXFrontmost", true);
        }
        // Con Benteveo activa, la otra app apaga sus menús y no recibe el teclado.
        let until = Instant::now() + Duration::from_millis(300);
        while !a.isActive() && Instant::now() < until && !main {
            std::thread::sleep(Duration::from_millis(8));
        }
    }
}

fn screen() -> Rect {
    let b = CGDisplayBounds(CGMainDisplayID());
    Rect { x: b.origin.x, y: b.origin.y, w: b.size.width, h: b.size.height }
}

fn window(app: &Ax) -> Option<Ax> {
    app.child("AXFocusedWindow").or_else(|| app.child("AXMainWindow"))
}

impl Default for Mac {
    fn default() -> Self {
        Self::new()
    }
}

impl Mac {
    pub fn new() -> Mac {
        Mac {
            eye: Eye::default(),
            apps: RwLock::default(),
            keys: Mutex::new(Keymap::read()),
            refs: Mutex::default(),
            next: AtomicU64::new(1),
            before: Mutex::default(),
            nudged: Mutex::default(),
            menus: Mutex::default(),
            user: AtomicU64::new(0),
            browser: Mutex::default(),
            favorites: Mutex::default(),
            shield: RwLock::default(),
        }
    }

    /// Rehace el índice de apps y el mapa del teclado. Va en segundo plano.
    pub fn refresh(&self) {
        autoreleasepool(|_| {
            let ix = Index::scan();
            *self.apps.write().unwrap() = ix;
        });
    }

    pub fn prefer_browser(&self, bundle: Option<String>) {
        *self.browser.lock().unwrap() = bundle;
    }

    pub fn prefer_apps(&self, by_topic: BTreeMap<String, String>) {
        *self.favorites.lock().unwrap() = by_topic;
    }

    /// Cada forma de nombrar una app, para corregir lo que se entendió de la voz.
    pub fn spoken(&self) -> Vec<(String, String)> {
        self.apps.read().unwrap().spoken()
    }

    /// Las apps instaladas.
    pub fn installed(&self) -> Vec<AppRef> {
        self.apps.read().unwrap().all().to_vec()
    }

    pub fn set_shield(&self, f: impl Fn(bool) + Send + Sync + 'static) {
        *self.shield.write().unwrap() = Some(Arc::new(f));
    }

    /// El usuario tocó algo con sus manos.
    pub fn user_acted(&self) {
        self.user.fetch_add(1, Ordering::AcqRel);
    }

    /// Chrome y las apps Electron arman el árbol solo si se lo piden.
    fn nudge(&self, app: &Ax, pid: i32, bundle: &str) {
        if !self.nudged.lock().unwrap().insert(pid) {
            return;
        }
        let b = bundle.to_lowercase();
        app.set_flag("AXManualAccessibility", true);
        if CHROMIUM.iter().any(|c| b.starts_with(c)) {
            app.set_flag("AXEnhancedUserInterface", true);
        }
    }

    /// Menús de la app, guardados un rato: casi no cambian y así el pedido empieza siempre igual.
    fn menus(&self, app: &Ax, pid: i32) -> Arc<Menus> {
        const FRESH: Duration = Duration::from_secs(180);
        if let Some((_, m)) = self.menus.lock().unwrap().get(&pid).filter(|(t, m)| t.elapsed() < FRESH && !m.list.is_empty()) {
            return m.clone();
        }
        let m = Arc::new(Menus::read(app, Duration::from_millis(250)));
        let mut all = self.menus.lock().unwrap();
        all.retain(|_, (t, _)| t.elapsed() < FRESH);
        all.insert(pid, (Instant::now(), m.clone()));
        m
    }

    fn command(&self, s: Option<&Snapshot>, n: u32, stop: &CancellationToken) -> Result<Outcome> {
        let r = s.and_then(|s| self.refs(s.id)).ok_or_else(|| anyhow!("sin lectura"))?;
        let ax = r.menus.get(n).ok_or_else(|| anyhow!("no existe"))?;
        if ax.flag("AXEnabled") == Some(false) {
            // Sin abrir el menú, el dato puede ser viejo: la app lo revisa recién cuando se despliega.
            let Some(top) = r.menus.top(n) else { return Ok(Outcome { failed: Some("esa opción está apagada ahora".into()), soft: false }) };
            top.perform("AXPress");
            let until = Instant::now() + Duration::from_millis(600);
            while ax.flag("AXEnabled") == Some(false) {
                if Instant::now() > until || stop.is_cancelled() {
                    top.perform("AXCancel");
                    return Ok(Outcome { failed: Some("esa opción está apagada ahora".into()), soft: false });
                }
                std::thread::sleep(Duration::from_millis(12));
            }
        }
        Ok(Outcome { failed: (!ax.perform("AXPress")).then(|| "el menú no respondió".into()), soft: false })
    }

    fn read(&self, hint: &str, cap: Duration, keep: bool) -> Result<Snapshot> {
        let from = Instant::now();
        if !trusted() {
            anyhow::bail!("falta el permiso de Accesibilidad");
        }
        let run = front().ok_or_else(|| anyhow!("no hay ninguna app adelante"))?;
        let pid = run.processIdentifier();
        let bundle = run.bundleIdentifier().map(|s| s.to_string()).unwrap_or_default();
        let app = Ax::app(pid);
        self.nudge(&app, pid, &bundle);
        let win = window(&app);
        let mut walk = Walk::new(hint, &bundle, cap);
        let mut frame = screen();
        let mut title = String::new();
        if let Some(w) = &win {
            title = w.string("AXTitle").unwrap_or_default();
            frame = w.rect().map(|r| r.intersect(&frame)).filter(|r| !r.is_empty()).unwrap_or(frame);
            // Un diálogo pegado a la ventana la bloquea entera: se lee solo el diálogo.
            let sheet = w.list("AXChildren", 60).into_iter().find(|c| c.string("AXRole").as_deref() == Some("AXSheet"));
            walk.visit(sheet.as_ref().unwrap_or(w), frame, 0);
        }
        // Mientras se cambia un nombre en Finder, el campo donde se escribe no figura en la ventana.
        if let Some(f) = app.child("AXFocusedUIElement") {
            walk.focus(&f);
        }
        let items = walk.finish();
        let id = self.next.fetch_add(1, Ordering::AcqRel);
        let (mut elements, axs): (Vec<Element>, Vec<Ax>) = items.into_iter().unzip();
        let menus = self.menus(&app, pid);
        let mut s = Snapshot {
            id,
            commands: menus.list.clone(),
            app: run.localizedName().map(|s| s.to_string()).unwrap_or_default(),
            bundle,
            pid,
            window: title,
            frame,
            url: walk.url.clone(),
            elements: vec![],
            truncated: walk.truncated,
            read_ms: 0.0,
        };
        s.elements = std::mem::take(&mut elements);
        if s.poor() && win.is_some() {
            self.add_seen(&mut s);
        }
        s.read_ms = from.elapsed().as_secs_f64() * 1000.0;
        if !keep {
            return Ok(s);
        }
        let mut r = self.refs.lock().unwrap();
        r.push_back(Arc::new(Refs { id, pid, items: axs, scroll: walk.scroll.map(|x| x.0), web: walk.web, menus }));
        while r.len() > 6 {
            r.pop_front();
        }
        Ok(s)
    }

    /// El árbol no alcanza: se suma el texto que se lee en la imagen, que se toca por posición.
    fn add_seen(&self, s: &mut Snapshot) {
        let known: Vec<String> = s.elements.iter().map(|e| normalize(&e.name)).collect();
        let new = |t: &str| {
            let t = normalize(t);
            t.chars().count() > 1 && !known.iter().any(|k| k.contains(&t))
        };
        for l in self.eye.read_text(s.frame).into_iter().filter(|l| new(&l.text)).take(50) {
            let n = s.elements.len() as u32 + 1;
            s.elements.push(Element { n, at: 0, role: Role::Seen, name: clip(&l.text, 90), value: None, rect: l.rect, selected: false, focused: false, disabled: false });
        }
    }

    fn refs(&self, id: u64) -> Option<Arc<Refs>> {
        self.refs.lock().unwrap().iter().find(|r| r.id == id).cloned()
    }

    /// Señas baratas de lo que hay adelante: app, ventana, foco y valor.
    fn pulse(&self) -> u64 {
        self.look().0
    }

    /// Las señas y qué parte de la pantalla ocupa la ventana en la que se trabaja.
    fn look(&self) -> (u64, Rect) {
        let mut h = std::collections::hash_map::DefaultHasher::new();
        let mut area = screen();
        let Some(run) = front() else { return (0, area) };
        let pid = run.processIdentifier();
        pid.hash(&mut h);
        let app = Ax::app(pid);
        app.timeout(0.1);
        if let Some(w) = window(&app) {
            w.string("AXTitle").hash(&mut h);
            w.list("AXChildren", 80).len().hash(&mut h);
            let r = w.rect();
            r.map(|r| (r.w as i64, r.h as i64)).hash(&mut h);
            // Con margen: un menú que se despliega puede salirse de la ventana.
            area = r.map_or(area, |r| Rect { x: r.x - 24.0, y: r.y - 24.0, w: r.w + 48.0, h: r.h + 48.0 });
        }
        if let Some(f) = app.child("AXFocusedUIElement") {
            f.string("AXRole").hash(&mut h);
            // De un campo de contraseña no se lee nada.
            if f.string("AXSubrole").as_deref() != Some("AXSecureTextField") {
                f.string("AXValue").map(|v| (v.len(), v.chars().rev().take(40).collect::<String>())).hash(&mut h);
                f.string("AXDescription").hash(&mut h);
            }
            f.rect().map(|r| (r.x as i64, r.y as i64)).hash(&mut h);
        }
        (h.finish(), area)
    }

    fn tap(&self, e: &Element, times: i64, stop: &CancellationToken) -> bool {
        let shield = self.shield.read().unwrap().clone();
        if let Some(s) = &shield {
            s(true);
        }
        let (x, y) = e.rect.center();
        let ok = input::click(x, y, times, stop);
        if let Some(s) = &shield {
            s(false);
        }
        ok
    }

    /// Toca un elemento por la vía directa. `None` si hay que usar el mouse.
    fn press(&self, e: &Element, ax: &Ax, double: bool) -> Option<Outcome> {
        let done = |soft| Some(Outcome { failed: None, soft });
        if double {
            return ax.actions().iter().any(|a| a == "AXOpen").then(|| ax.perform("AXOpen")).filter(|ok| *ok).and_then(|_| done(true));
        }
        match e.role {
            Role::Row | Role::File => (ax.settable("AXSelected") && ax.set_flag("AXSelected", true)).then(|| done(true)).flatten(),
            Role::Field | Role::Textarea => (ax.set_flag("AXFocused", true) && ax.flag("AXFocused") == Some(true)).then(|| done(false)).flatten(),
            _ => ax.actions().iter().any(|a| a == "AXPress").then(|| ax.perform("AXPress")).filter(|ok| *ok).and_then(|_| done(true)),
        }
    }

    fn click(&self, s: Option<&Snapshot>, n: u32, double: bool, real: bool, stop: &CancellationToken) -> Result<Outcome> {
        let s = s.ok_or_else(|| anyhow!("sin lectura"))?;
        let e = s.get(n).ok_or_else(|| anyhow!("no existe"))?;
        let ax = self.refs(s.id).and_then(|r| r.items.get(e.place() as usize - 1).cloned()).filter(|_| !matches!(e.role, Role::Seen | Role::Spot));
        if !real && let Some(o) = ax.as_ref().and_then(|a| self.press(e, a, double)) {
            return Ok(o);
        }
        // La posición pudo cambiar desde la lectura.
        let mut e = e.clone();
        if let Some(r) = ax.and_then(|a| a.rect()).map(|r| r.intersect(&s.frame)).filter(|r| !r.is_empty()) {
            e.rect = r;
        }
        if !self.tap(&e, if double { 2 } else { 1 }, stop) {
            return Ok(Outcome { failed: Some("frenado".into()), soft: false });
        }
        Ok(Outcome::default())
    }

    fn write(&self, s: Option<&Snapshot>, text: &str, into: Option<u32>, (enter, over): (bool, bool), stop: &CancellationToken) -> Result<Outcome> {
        let e = into.and_then(|n| s?.get(n));
        if let (Some(e), Some(n)) = (e, into) {
            if !e.focused {
                self.click(s, n, false, false, stop)?;
            }
            let app = Ax::app(s.map_or(0, |s| s.pid));
            // El foco tarda un instante en llegar: se espera a verlo, no un tiempo fijo.
            let until = Instant::now() + Duration::from_millis(300);
            while !app.child("AXFocusedUIElement").and_then(|f| f.string("AXRole")).is_some_and(|r| r.starts_with("AXText") || r == "AXComboBox") {
                if Instant::now() > until {
                    self.tap(e, 1, stop);
                    break;
                }
                std::thread::sleep(Duration::from_millis(8));
            }
        }
        let run = front().ok_or_else(|| anyhow!("no hay ninguna app adelante"))?;
        let focus = Ax::app(run.processIdentifier()).child("AXFocusedUIElement");
        let secure = focus.as_ref().and_then(|f| f.string("AXSubrole")).as_deref() == Some("AXSecureTextField");
        if secure || input::secure_input() {
            return Ok(Outcome { failed: Some("es un campo de contraseña".into()), soft: false });
        }
        if stop.is_cancelled() {
            return Ok(Outcome { failed: Some("frenado".into()), soft: false });
        }
        // Se vuelve a leer justo antes de escribir: si el texto no es el que se miró al decidir
        // (otra nota, un documento que se abrió en el medio), no se toca.
        if let Some(now) = focus.as_ref().and_then(crate::ax::long_text)
            && !now.is_empty()
            && e.and_then(|e| e.value.as_deref()).unwrap_or("") != now
        {
            return Ok(Outcome { failed: Some("ahí hay otro texto, no se escribió nada".into()), soft: false });
        }
        let keys = self.keys.lock().unwrap();
        let long = e.is_some_and(|e| e.role == Role::Textarea);
        if e.is_some_and(|e| e.value.as_deref().is_some_and(|v| !v.is_empty())) {
            // En un campo de una línea se reemplaza lo que había; en un texto largo se sigue al final.
            keys.press(&Chord { cmd: true, key: if long && !over { "down" } else { "a" }.into(), ..Default::default() });
        }
        // En los chats, Enter manda el mensaje: ahí el salto de línea va con mayúsculas.
        let bundle = run.bundleIdentifier().map(|b| b.to_string()).unwrap_or_default();
        let plain = ["com.apple.Notes", "com.apple.TextEdit", "com.apple.mail", "com.apple.iWork.Pages"].contains(&bundle.as_str());
        let one_line = text.replace('\n', " ");
        let next = format!("\n{text}");
        let append = long && !over && e.is_some_and(|e| e.value.as_deref().is_some_and(|v| !v.trim().is_empty()));
        let body = if append {
            &next
        } else if long || e.is_none() {
            text
        } else {
            &one_line
        };
        if !input::text(body, if e.is_none() { 1 } else { 8 }, input::RETURN, if plain { CGEventFlags(0) } else { input::SHIFT }, stop) {
            return Ok(Outcome { failed: Some("frenado".into()), soft: false });
        }
        if enter {
            keys.press(&Chord { key: "return".into(), ..Default::default() });
        }
        Ok(Outcome::default())
    }

    fn open_app(&self, name: &str, stop: &CancellationToken) -> Result<Outcome> {
        let Some(a) = self.find_app(name) else { return Ok(Outcome { failed: Some(format!("no hay ninguna app «{name}»")), soft: false }) };
        let is_front = || front().and_then(|f| f.bundleIdentifier()).is_some_and(|b| b.to_string() == a.bundle);
        if is_front() && window(&Ax::app(front().map_or(0, |f| f.processIdentifier()))).is_some() {
            return Ok(Outcome::default());
        }
        let url = NSURL::fileURLWithPath(&NSString::from_str(&a.path));
        NSWorkspace::sharedWorkspace().openApplicationAtURL_configuration_completionHandler(&url, &NSWorkspaceOpenConfiguration::configuration(), None);
        let until = Instant::now() + Duration::from_secs(5);
        while !is_front() {
            if stop.is_cancelled() || Instant::now() > until {
                return Ok(Outcome { failed: Some("la app no pasó adelante".into()), soft: false });
            }
            std::thread::sleep(Duration::from_millis(15));
        }
        Ok(Outcome::default())
    }

    fn open_url(&self, u: &str) -> Result<Outcome> {
        let u = if u.contains("://") { u.to_string() } else { format!("https://{u}") };
        if !u.starts_with("http://") && !u.starts_with("https://") {
            return Ok(Outcome { failed: Some("solo se abren páginas web".into()), soft: false });
        }
        let url = NSURL::URLWithString(&NSString::from_str(&u)).ok_or_else(|| anyhow!("dirección inválida"))?;
        let ws = NSWorkspace::sharedWorkspace();
        let liked = self.browser.lock().unwrap().clone().and_then(|b| ws.URLForApplicationWithBundleIdentifier(&NSString::from_str(&b)));
        // Si ya hay un navegador adelante, se abre en ese.
        let here = front().filter(|f| {
            let b = f.bundleIdentifier().map(|b| b.to_string().to_lowercase()).unwrap_or_default();
            b == "com.apple.safari" || b == "org.mozilla.firefox" || CHROMIUM.iter().any(|c| b.starts_with(c))
        });
        match liked.or_else(|| here.and_then(|f| f.bundleURL())) {
            Some(app) => {
                ws.openURLs_withApplicationAtURL_configuration_completionHandler(&NSArray::from_slice(&[&*url]), &app, &NSWorkspaceOpenConfiguration::configuration(), None);
                Ok(Outcome::default())
            }
            None => Ok(Outcome { failed: (!ws.openURL(&url)).then(|| "no se pudo abrir".into()), soft: false }),
        }
    }

    fn scroll(&self, s: Option<&Snapshot>, d: Scroll) -> Outcome {
        let refs = s.and_then(|s| self.refs(s.id));
        let area = refs.as_ref().and_then(|r| r.scroll.clone());
        let action = if d == Scroll::Down { "AXScrollDownByPage" } else { "AXScrollUpByPage" };
        if let Some(a) = &area
            && a.actions().iter().any(|x| x == action)
            && a.perform(action)
        {
            return Outcome::default();
        }
        let r = area.and_then(|a| a.rect()).or(s.map(|s| s.frame)).unwrap_or_else(screen);
        let (x, y) = r.center();
        input::wheel(x, y, if d == Scroll::Down { -12 } else { 12 });
        Outcome::default()
    }

    fn quit(&self, name: &str) -> Outcome {
        let Some(a) = self.find_app(name) else { return Outcome { failed: Some(format!("no hay ninguna app «{name}»")), soft: false } };
        let running = NSRunningApplication::runningApplicationsWithBundleIdentifier(&NSString::from_str(&a.bundle));
        // Con aviso: si hay algo sin guardar, la app pregunta.
        let n = running.iter().filter(|r| r.terminate()).count();
        Outcome { failed: (n == 0).then(|| "no estaba abierta".into()), soft: false }
    }

    fn quiet(&self) -> Quiet {
        Quiet { last: self.before.lock().unwrap().unwrap_or_else(|| self.pulse()), calm: Instant::now(), moved: false }
    }

    /// Una mirada. Avisa cuando la pantalla cambió y ya se quedó quieta, o cuando se llegó al tope.
    fn tick(&self, q: &mut Quiet, since: Instant, still: Duration, cap: Duration) -> bool {
        let (p, area) = self.look();
        if p != q.last {
            *q = Quiet { last: p, calm: Instant::now(), moved: true };
        }
        if let Some(t) = self.eye.last_change(area).filter(|t| *t > since) {
            q.moved = true;
            q.calm = q.calm.max(t);
        }
        let spent = since.elapsed();
        let long = Duration::from_secs(4);
        // Una ventana que no para de moverse (un video) no puede frenar el trabajo.
        let calm = q.calm.elapsed() >= still || spent > Duration::from_millis(500) + still;
        (q.moved && calm && (!self.loading() || spent > long)) || (spent >= cap && !(q.moved && self.loading() && spent < long))
    }

    fn pause(&self) {
        if self.eye.watching() {
            self.eye.wait(Duration::from_millis(20));
        } else {
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    fn loading(&self) -> bool {
        let Some(r) = self.refs.lock().unwrap().back().cloned() else { return false };
        r.web.as_ref().is_some_and(|w| w.flag("AXLoaded") == Some(false)) && front().is_some_and(|f| f.processIdentifier() == r.pid)
    }
}

struct Pane {
    pid: i32,
    id: i64,
    /// 0 las comunes; más arriba, las que flotan.
    layer: i64,
    rect: Rect,
}

/// Ventanas que se ven, de la de adelante a la de atrás.
fn panes() -> Vec<Pane> {
    use objc2_core_foundation::{CFDictionary, CFNumber, CFString, CFType};
    use objc2_core_graphics::{CGWindowListCopyWindowInfo, CGWindowListOption, kCGWindowBounds, kCGWindowLayer, kCGWindowNumber, kCGWindowOwnerPID};
    let Some(all) = CGWindowListCopyWindowInfo(CGWindowListOption::OptionOnScreenOnly | CGWindowListOption::ExcludeDesktopElements, 0) else { return vec![] };
    // SAFETY: la lista trae un diccionario por ventana, con claves de texto.
    let all: &objc2_core_foundation::CFArray<CFDictionary<CFString, CFType>> = unsafe { &*(&*all as *const objc2_core_foundation::CFArray).cast() };
    all.iter()
        .filter_map(|w| {
            let num = |k: &CFString| w.get(k).and_then(|v| v.downcast::<CFNumber>().ok()).and_then(|n| n.as_i64());
            let (owner, layer, id, bounds) = unsafe { (num(kCGWindowOwnerPID), num(kCGWindowLayer), num(kCGWindowNumber), w.get(kCGWindowBounds)) };
            let mut r = objc2_core_foundation::CGRect::ZERO;
            let b = bounds?.downcast::<CFDictionary>().ok()?;
            let sized = unsafe { objc2_core_graphics::CGRectMakeWithDictionaryRepresentation(Some(&b), &mut r) };
            sized.then_some(Pane { pid: owner? as i32, id: id?, layer: layer?, rect: Rect { x: r.origin.x, y: r.origin.y, w: r.size.width, h: r.size.height } })
        })
        .collect()
}

/// De esa parte de la pantalla, los procesos que tienen algo a la vista.
pub fn over(area: Rect) -> Vec<i32> {
    panes().into_iter().filter(|p| !p.rect.intersect(&area).is_empty()).map(|p| p.pid).collect()
}

/// Ventanas comunes, de la de adelante a la de atrás: de qué proceso son, su número y su tamaño.
fn windows() -> Vec<(i32, i64, f64, f64)> {
    panes().into_iter().filter(|p| p.layer == 0).map(|p| (p.pid, p.id, p.rect.w, p.rect.h)).collect()
}

/// Números de las ventanas grandes de una app, de la de adelante a la de atrás.
pub fn windows_of(pid: i32) -> Vec<i64> {
    windows().into_iter().filter(|(p, _, w, h)| *p == pid && *w > 500.0 && *h > 400.0).map(|(_, id, ..)| id).collect()
}

/// Las últimas señas de la pantalla y desde cuándo no cambian.
struct Quiet {
    last: u64,
    calm: Instant,
    moved: bool,
}

impl Apps for Mac {
    fn find_app(&self, name: &str) -> Option<AppRef> {
        self.apps.read().unwrap().find(name)
    }
    fn exact_app(&self, name: &str) -> Option<AppRef> {
        self.apps.read().unwrap().exact(name)
    }
    fn apps_for(&self, topic: &str) -> Vec<AppRef> {
        let mut v = self.apps.read().unwrap().of_topic(topic);
        let liked = self.favorites.lock().unwrap().get(topic).cloned();
        if let Some(i) = liked.and_then(|b| v.iter().position(|a| a.bundle.eq_ignore_ascii_case(&b))) {
            return vec![v.swap_remove(i)];
        }
        // Las de Apple vienen con la Mac. Si instaló una sola más, es la que eligió.
        let chosen: Vec<AppRef> = v.iter().filter(|a| !a.bundle.starts_with("com.apple.")).cloned().collect();
        if chosen.is_empty() { v } else { chosen }
    }
    fn similar(&self, name: &str) -> Vec<String> {
        self.apps.read().unwrap().similar(name)
    }
}

impl Desktop for Mac {
    fn observe(&self, hint: &str) -> Result<Snapshot> {
        autoreleasepool(|_| self.read(hint, Duration::from_millis(350), true))
    }

    fn act(&self, a: &Action, s: Option<&Snapshot>, real: bool, stop: &CancellationToken) -> Result<Outcome> {
        autoreleasepool(|_| {
            give_back();
            *self.before.lock().unwrap() = Some(self.pulse());
            if stop.is_cancelled() {
                return Ok(Outcome { failed: Some("frenado".into()), soft: false });
            }
            Ok(match a {
                // El motor ya lo cambió por un lugar.
                Action::Find(_) => Outcome { failed: Some("sin ubicar".into()), soft: false },
                Action::Click(n) => self.click(s, *n, false, real, stop)?,
                Action::Double(n) => self.click(s, *n, true, real, stop)?,
                Action::Menu(n) => self.command(s, *n, stop)?,
                Action::Type { text, into, enter, over } => self.write(s, text, *into, (*enter, *over), stop)?,
                Action::Key(k) => {
                    let c = Chord::parse(k).ok_or_else(|| anyhow!("no conozco la tecla {k}"))?;
                    if input::secure_input() {
                        return Ok(Outcome { failed: Some("es un campo de contraseña".into()), soft: false });
                    }
                    Outcome { failed: (!self.keys.lock().unwrap().press(&c)).then(|| format!("no conozco la tecla {k}")), soft: false }
                }
                Action::Open(x) => self.open_app(x, stop)?,
                Action::Url(u) => self.open_url(u)?,
                Action::Scroll(d) => self.scroll(s, *d),
                Action::Quit(x) => self.quit(x),
                Action::Volume(v) => Outcome { failed: (!audio::set(*v)).then(|| "esta salida no deja cambiar el volumen".into()), soft: false },
                Action::Point(_) => Outcome::default(),
            })
        })
    }

    fn settle(&self, since: Instant, still: Duration, cap: Duration, stop: &CancellationToken) -> bool {
        autoreleasepool(|_| {
            let mut q = self.quiet();
            while !stop.is_cancelled() {
                if self.tick(&mut q, since, still, cap) {
                    break;
                }
                self.pause();
            }
            q.moved
        })
    }

    fn stir(&self, since: Instant, cap: Duration, stop: &CancellationToken) -> bool {
        autoreleasepool(|_| {
            let mut last = self.before.lock().unwrap().unwrap_or_else(|| self.pulse());
            let (mut calm, mut moved) = (since, false);
            loop {
                let (p, area) = self.look();
                if p != last {
                    last = p;
                    calm = Instant::now();
                    moved = true;
                }
                moved |= self.eye.last_change(area).is_some_and(|t| t > since);
                let spent = since.elapsed();
                if stop.is_cancelled() || (moved && calm.elapsed() >= Duration::from_millis(60) && !self.loading()) || (spent >= cap && !(moved && self.loading() && spent < Duration::from_secs(4))) {
                    return moved;
                }
                std::thread::sleep(Duration::from_millis(15));
            }
        })
    }

    fn watch(&self, hint: &str, rest: Rest, stop: &CancellationToken, same: &dyn Fn(Snapshot) -> bool) -> bool {
        // Todo en un mismo hilo: mirar la pantalla, leer y volver a mirar.
        autoreleasepool(|_| {
            let mut q = self.quiet();
            let mut last = Instant::now();
            loop {
                let end = self.tick(&mut q, rest.since, rest.calm, rest.cap);
                if stop.is_cancelled() {
                    return false;
                }
                if end || last.elapsed() >= Duration::from_millis(90) {
                    if self.read(hint, Duration::from_millis(350), false).is_ok_and(|s| !same(s)) {
                        return true;
                    }
                    last = Instant::now();
                }
                if end {
                    return false;
                }
                self.pause();
            }
        })
    }

    fn image(&self, area: Rect) -> Option<Vec<u8>> {
        autoreleasepool(|_| self.eye.jpeg(area, 1536))
    }

    fn await_user(&self, stop: &CancellationToken) {
        let n = self.user.load(Ordering::Acquire);
        let from = Instant::now();
        *self.before.lock().unwrap() = Some(autoreleasepool(|_| self.pulse()));
        while self.user.load(Ordering::Acquire) == n && !stop.is_cancelled() && from.elapsed() < Duration::from_secs(120) {
            std::thread::sleep(Duration::from_millis(25));
        }
        self.settle(Instant::now(), Duration::from_millis(80), Duration::from_millis(1200), stop);
    }
}

/// Estado de los permisos del sistema.
pub fn permissions() -> (bool, bool) {
    (trusted(), eye::allowed())
}
