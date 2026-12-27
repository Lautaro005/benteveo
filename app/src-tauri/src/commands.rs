//! Lo que las ventanas le pueden pedir a Benteveo.

use crate::{
    keys, login,
    prefs::{self, Named, Pace, Prefs, Theme, Welcome, folder},
    providers::{self, ModelRow, Provider, Row},
    session::{self, Session, State, Status},
    tray, voice, windows,
};
use benteveo_core::{
    i18n::{LOCALES, locale},
    models::{Kind, Server},
    safety::Blocked,
    types::{Mode, Rect},
};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, time::Duration};
use tauri::{AppHandle, Emitter, Manager, WebviewWindow};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Modifiers, Shortcut};

#[derive(Serialize)]
pub struct Boot {
    ui: BTreeMap<String, String>,
    lang: String,
    /// Los idiomas con la interfaz completa.
    langs: Vec<(String, String)>,
    status: Status,
    settings: Settings,
    version: &'static str,
}

/// Lo que las ventanas necesitan saber de las preferencias.
#[derive(Serialize)]
pub struct Settings {
    lang: Option<String>,
    theme: Theme,
    shortcut: String,
    login: bool,
    pace: Pace,
    confirm: prefs::Confirm,
    cursor: prefs::Cursor,
    memory: prefs::Memory,
    voice: prefs::Voice,
    welcome: Welcome,
    updates: bool,
    /// `servidor|modelo` de cada función. Vacío: automático.
    model: Option<String>,
    eyes: Option<String>,
}

fn settings(p: &Prefs) -> Settings {
    Settings {
        lang: p.lang.clone(),
        theme: p.theme,
        shortcut: p.shortcut.clone(),
        login: login::on(),
        pace: p.pace,
        confirm: p.confirm,
        cursor: p.cursor,
        memory: p.memory,
        voice: p.voice.clone(),
        welcome: p.welcome,
        updates: p.updates,
        model: p.model.as_ref().map(|m| m.slot()),
        eyes: p.eyes.as_ref().map(|m| m.slot()),
    }
}

#[tauri::command]
pub fn boot(s: State) -> Boot {
    let p = s.prefs.read().unwrap();
    let l = locale(&p.ui_lang());
    // Un idioma que Benteveo entiende pero todavía no tiene la interfaz traducida la muestra en inglés.
    let shown = if l.complete() { l } else { locale("en") };
    Boot {
        ui: shown.ui_all().into_iter().map(|(k, v)| (k.to_string(), v.to_string())).collect(),
        lang: shown.code.into(),
        langs: LOCALES.iter().filter(|l| l.complete()).map(|l| (l.code.to_string(), l.name.clone())).collect(),
        status: s.status(),
        settings: settings(&p),
        version: env!("CARGO_PKG_VERSION"),
    }
}

#[tauri::command]
pub fn status(s: State) -> Status {
    s.status()
}

#[tauri::command]
pub fn ask(app: AppHandle, text: String, guide: bool, sent: f64) {
    let text = text.trim().to_string();
    if !text.is_empty() {
        voice::typed(&app);
        session::ask(&app, text, if guide { Mode::Guide } else { Mode::Do }, sent);
    }
}

#[tauri::command]
pub fn stop(app: AppHandle) {
    session::stop(&app);
}

#[tauri::command]
pub fn answer(app: AppHandle, s: State, id: u64, yes: bool) {
    // Contestó: no hace falta terminar de leerle la pregunta.
    voice::hush(&app);
    if let Some(h) = s.current() {
        h.answer(id, yes);
    }
}

/// El usuario se puso a escribir una corrección: mientras tanto no se toca nada.
#[tauri::command]
pub fn hold(s: State) {
    if let Some(h) = s.current() {
        h.release();
    }
}

#[tauri::command]
pub fn resume(app: AppHandle, s: State) {
    session::on_main(&app, |ui, _| ui.bar.yield_keyboard());
    if let Some(h) = s.current() {
        h.resume();
    }
}

#[tauri::command]
pub fn painted(app: AppHandle) {
    session::painted(&app);
}

#[tauri::command]
pub fn close(app: AppHandle) {
    session::close(&app);
}

#[tauri::command]
pub fn size(app: AppHandle, above: f64, below: f64) {
    session::size(&app, above.clamp(40.0, 460.0), below.clamp(0.0, 80.0));
}

#[tauri::command]
pub fn permission(app: AppHandle, which: String) {
    let a = app.clone();
    session::on_main(&app, move |_, _| {
        let pane = if which == "ax" {
            benteveo_macos::desktop::ask_trust();
            "Privacy_Accessibility"
        } else if which == "mic" {
            use benteveo_macos::voice::{Access, access, ask_access};
            if access() == Access::New {
                // La primera vez alcanza con el cartel de macOS.
                return ask_access(move |_| drop(a.emit("status", a.state::<Session>().status())));
            }
            "Privacy_Microphone"
        } else {
            objc2_core_graphics::CGRequestScreenCaptureAccess();
            "Privacy_ScreenCapture"
        };
        let _ = std::process::Command::new("/usr/bin/open").arg(format!("x-apple.systempreferences:com.apple.preference.security?{pane}")).spawn();
    });
}

/// macOS aplica el permiso de grabar la pantalla recién cuando la app vuelve a abrirse.
#[tauri::command]
pub fn relaunch(app: AppHandle) {
    app.restart();
}

#[tauri::command]
pub fn show(app: AppHandle, what: String, section: String) {
    match what.as_str() {
        "settings" => windows::open(&app, "settings", &section),
        "welcome" => windows::open(&app, "welcome", ""),
        _ => session::open(&app),
    }
}

/// Un cambio de preferencias. Solo entra lo que está en esta lista.
#[derive(Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct Change {
    lang: Option<String>,
    theme: Option<Theme>,
    shortcut: Option<String>,
    login: Option<bool>,
    pace: Option<Pace>,
    confirm: Option<prefs::Confirm>,
    cursor: Option<prefs::Cursor>,
    memory: Option<prefs::Memory>,
    voice: Option<prefs::Voice>,
    welcome: Option<Welcome>,
    updates: Option<bool>,
}

#[tauri::command]
pub fn set(app: AppHandle, s: State, change: Change) -> Result<Settings, &'static str> {
    if let Some(k) = &change.shortcut {
        shortcut(&app, &s, k)?;
    }
    if let Some(on) = change.login
        && !login::set(on)
    {
        return Err("login_failed");
    }
    {
        let mut p = s.prefs.write().unwrap();
        // Vacío es «el del sistema».
        if let Some(l) = change.lang {
            p.lang = Some(l).filter(|l| !l.is_empty());
            p.welcome = change.welcome.unwrap_or(p.welcome);
        }
        p.theme = change.theme.unwrap_or(p.theme);
        p.pace = change.pace.unwrap_or(p.pace);
        p.confirm = change.confirm.unwrap_or(p.confirm);
        p.cursor = change.cursor.unwrap_or(p.cursor);
        p.memory = change.memory.unwrap_or(p.memory);
        if let Some(v) = change.voice {
            p.voice = v;
        }
        p.welcome = change.welcome.unwrap_or(p.welcome);
        p.updates = change.updates.unwrap_or(p.updates);
        p.save().map_err(|_| "save_failed")?;
    }
    windows::theme(&app);
    let (c, now) = {
        let p = s.prefs.read().unwrap();
        (p.cursor, settings(&p))
    };
    session::on_main(&app, move |ui, _| ui.overlay.look(c.big, c.label));
    voice::speed(&app, now.voice.speed.rate());
    tray::refresh(&app);
    let _ = app.emit("settings", ());
    let _ = app.emit("status", s.status());
    Ok(now)
}

/// El atajo nuevo se prueba antes de soltar el viejo.
fn shortcut(app: &AppHandle, s: &Session, k: &str) -> Result<(), &'static str> {
    let new: Shortcut = k.parse().map_err(|_| "shortcut_bad")?;
    // Con Mayúsculas sola se escribe: no alcanza para un atajo.
    if !new.mods.intersects(Modifiers::SUPER | Modifiers::CONTROL | Modifiers::ALT) {
        return Err("shortcut_bad");
    }
    let g = app.global_shortcut();
    let old = s.prefs.read().unwrap().shortcut.clone();
    let _ = g.unregister_all();
    if g.register(new).is_err() {
        let _ = g.register(old.as_str());
        return Err("shortcut_taken");
    }
    s.prefs.write().unwrap().shortcut = k.into();
    Ok(())
}

/// Mientras se elige un atajo, el actual no tiene que abrir la barra.
#[tauri::command]
pub fn shortcut_pause(app: AppHandle, s: State, on: bool) {
    let _ = app.global_shortcut().unregister_all();
    if !on {
        let k = s.prefs.read().unwrap().shortcut.clone();
        let _ = app.global_shortcut().register(k.as_str());
    }
}

#[tauri::command]
pub fn provider_list(s: State) -> Vec<Row> {
    providers::rows(&s.prefs.read().unwrap())
}

#[tauri::command]
pub async fn provider(app: AppHandle, base: String) -> Option<Provider> {
    providers::provider(&app, &base).await
}

#[tauri::command]
pub async fn provider_fix(app: AppHandle, base: String) -> Option<Provider> {
    providers::fix(&app, &base).await
}

#[tauri::command]
pub fn key_page(s: State, base: String) {
    let kind = providers::rows(&s.prefs.read().unwrap()).into_iter().find(|r| r.base == base).map(|r| r.kind);
    if let Some(url) = kind.map(providers::page).filter(|u| !u.is_empty()) {
        let _ = std::process::Command::new("/usr/bin/open").arg(url).spawn();
    }
}

/// Guarda o borra una clave. La interfaz nunca la vuelve a ver.
#[tauri::command]
pub async fn key(app: AppHandle, base: String, key: String) -> Result<Option<Provider>, &'static str> {
    let key = key.trim();
    if key.is_empty() {
        keys::remove(&base);
    } else if key.contains(char::is_whitespace) || !keys::set(&base, key) {
        return Err("key_failed");
    }
    session::forget_model(&app);
    Ok(providers::provider(&app, &base).await)
}

#[tauri::command]
pub async fn server_add(app: AppHandle, s: State<'_>, address: String, key: String) -> Result<Row, &'static str> {
    let base = providers::address(&address)?;
    if providers::rows(&s.prefs.read().unwrap()).iter().any(|r| r.base == base) {
        return Err("server_twice");
    }
    if !key.trim().is_empty() && !keys::set(&base, key.trim()) {
        return Err("key_failed");
    }
    {
        let mut p = s.prefs.write().unwrap();
        p.servers.push(Server { base: base.clone(), ..Server::new(Kind::Custom) });
        p.save().map_err(|_| "save_failed")?;
    }
    let _ = app.emit("settings", ());
    let rows = providers::rows(&s.prefs.read().unwrap());
    rows.into_iter().find(|r| r.base == base).ok_or("save_failed")
}

#[tauri::command]
pub fn server_remove(app: AppHandle, s: State, base: String) {
    keys::remove(&base);
    {
        let mut p = s.prefs.write().unwrap();
        p.servers.retain(|x| x.base != base);
        p.agreed.retain(|x| *x != base && *x != providers::for_eyes(&base));
        let gone = |m: &Option<benteveo_core::models::Model>| m.as_ref().is_some_and(|m| m.server.base == base);
        if gone(&p.model) {
            p.model = None;
        }
        if gone(&p.eyes) {
            p.eyes = None;
        }
        let _ = p.save();
    }
    session::forget_model(&app);
    let _ = app.emit("settings", ());
}

#[tauri::command]
pub async fn model_try(app: AppHandle, slot: String) -> Result<ModelRow, String> {
    providers::try_model(&app, &slot).await
}

/// Elige un modelo para una función. Uno de afuera hace falta aceptarlo: ve lo que hay en pantalla.
#[tauri::command]
pub async fn model_choose(app: AppHandle, s: State<'_>, slot: Option<String>, eyes: bool, agree: bool) -> Result<Settings, &'static str> {
    let m = match &slot {
        Some(slot) => Some(s.known(slot).await.ok_or("trouble_offline")?),
        None => None,
    };
    {
        let mut p = s.prefs.write().unwrap();
        if let Some(m) = &m
            && !m.server.on_this_mac()
            && !p.agreed.contains(&m.server.base)
            && !(eyes && p.agreed.contains(&providers::for_eyes(&m.server.base)))
        {
            if !agree {
                return Err("must_agree");
            }
            // Ubicar en la imagen recibe menos: aceptarlo no vale para decidir.
            p.agreed.push(if eyes { providers::for_eyes(&m.server.base) } else { m.server.base.clone() });
        }
        if eyes {
            p.eyes = m
        } else {
            p.model = m
        }
        p.save().map_err(|_| "save_failed")?;
    }
    session::forget_model(&app);
    tray::refresh(&app);
    let _ = app.emit("settings", ());
    let p = s.prefs.read().unwrap();
    Ok(settings(&p))
}

/// Prende o apaga un modelo. Uno apagado no aparece en ningún lado para elegir.
#[tauri::command]
pub fn model_toggle(app: AppHandle, s: State, slot: String, on: bool) -> Settings {
    {
        let mut p = s.prefs.write().unwrap();
        p.off.retain(|x| *x != slot);
        if !on {
            if p.model.as_ref().is_some_and(|m| m.slot() == slot) {
                p.model = None;
            }
            if p.eyes.as_ref().is_some_and(|m| m.slot() == slot) {
                p.eyes = None;
            }
            p.off.push(slot);
        }
        let _ = p.save();
    }
    session::forget_model(&app);
    tray::refresh(&app);
    let _ = app.emit("settings", ());
    let p = s.prefs.read().unwrap();
    settings(&p)
}

#[derive(Serialize)]
pub struct Advice {
    gigas: u32,
    /// El mejor de los que ya hay en esta compu.
    slot: Option<String>,
    name: Option<String>,
    /// Pasó la prueba de tareas en una Mac como esta.
    measured: bool,
    /// Qué bajar si no hay ninguno que sirva.
    download: Option<&'static str>,
    /// El que se va a usar ahora.
    now: Option<String>,
}

#[tauri::command]
pub async fn advice(s: State<'_>) -> Result<Advice, ()> {
    let gigas = session::memory_gigas();
    let best = s.best_local().await;
    let measured = best.as_ref().is_some_and(|m| m.fits(gigas));
    Ok(Advice {
        gigas,
        measured,
        slot: best.as_ref().map(|m| m.slot()),
        name: best.as_ref().map(|m| m.name.clone()),
        download: benteveo_core::models::suggested(gigas).filter(|_| !measured),
        now: s.resolve_model().await.map(|m| m.0.slot()),
    })
}

#[derive(Serialize)]
pub struct BlockedList {
    apps: Vec<BlockedItem>,
    sites: Vec<BlockedItem>,
    /// Apps instaladas que se pueden sumar.
    others: Vec<Named>,
}
#[derive(Serialize)]
pub struct BlockedItem {
    id: String,
    name: String,
    /// La sumó el usuario.
    own: bool,
}

#[tauri::command]
pub fn blocked(s: State) -> BlockedList {
    let p = s.prefs.read().unwrap();
    let base = Blocked::default();
    let here = s.mac.installed();
    let find = |id: &str| here.iter().find(|a| a.bundle.eq_ignore_ascii_case(id)).map(|a| a.name.clone());
    let on = |x: &&String| !p.unblock.contains(x);
    let mut apps: Vec<BlockedItem> = p.block_apps.iter().map(|a| BlockedItem { id: a.id.clone(), name: a.name.clone(), own: true }).collect();
    // De fábrica se nombran solo las que están instaladas; las demás siguen bloqueadas igual.
    apps.extend(base.bundles.iter().filter(on).filter_map(|b| Some(BlockedItem { id: b.clone(), name: find(b)?, own: false })));
    let mut sites: Vec<BlockedItem> = p.block_sites.iter().map(|h| BlockedItem { id: h.clone(), name: h.clone(), own: true }).collect();
    sites.extend(base.hosts.iter().filter(on).map(|h| BlockedItem { id: h.clone(), name: h.clone(), own: false }));
    let taken = p.blocked();
    let mut others: Vec<Named> = here.iter().filter(|a| !taken.app(&a.bundle)).map(|a| Named { id: a.bundle.clone(), name: a.name.clone() }).collect();
    others.sort_by_key(|a| a.name.to_lowercase());
    BlockedList { apps, sites, others }
}

#[tauri::command]
pub fn block(s: State, id: String, name: String, site: bool, on: bool) -> Result<BlockedList, &'static str> {
    let id = if site {
        let h = id.trim().to_lowercase();
        let h = h.split("://").last().unwrap_or("").split(['/', '?', '#']).next().unwrap_or("").trim_start_matches("www.").to_string();
        if !h.contains('.') || h.contains(char::is_whitespace) || h.starts_with('.') || h.ends_with('.') {
            return Err("site_bad");
        }
        h
    } else {
        id
    };
    {
        let mut p = s.prefs.write().unwrap();
        let low = id.to_lowercase();
        p.block_apps.retain(|a| a.id != id);
        p.block_sites.retain(|h| *h != id);
        p.unblock.retain(|x| *x != low);
        let base = Blocked::default();
        let known = base.bundles.contains(&low) || base.hosts.contains(&low);
        match (on, known) {
            (true, false) if site => p.block_sites.push(id),
            (true, false) => p.block_apps.push(Named { id, name }),
            (false, true) => p.unblock.push(low),
            _ => {}
        }
        p.save().map_err(|_| "save_failed")?;
    }
    Ok(blocked(s))
}

#[derive(Serialize)]
pub struct Entry {
    at: u64,
    model: Option<String>,
    ok: bool,
    stopped: bool,
    did: Vec<String>,
    seconds: f64,
}

/// Los últimos pedidos, del más nuevo al más viejo.
#[tauri::command]
pub fn log_read() -> Vec<Entry> {
    let text = std::fs::read_to_string(folder().join("log/actions.jsonl")).unwrap_or_default();
    let read = |l: &str| -> Option<Entry> {
        let v: serde_json::Value = serde_json::from_str(l).ok()?;
        (v["kind"] == "task").then(|| Entry {
            at: v["at"].as_u64().unwrap_or(0),
            model: v["model"].as_str().map(String::from),
            ok: v["ok"] == true,
            stopped: v["stopped"] == true,
            did: v["did"].as_array().map_or(vec![], |a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()),
            seconds: v["total_ms"].as_f64().unwrap_or(0.0) / 1000.0,
        })
    };
    text.lines().rev().filter_map(read).take(100).collect()
}

#[tauri::command]
pub fn log_clear() {
    let _ = std::fs::remove_file(folder().join("log/actions.jsonl"));
}

/// Borra todo lo que Benteveo guardó en esta compu y vuelve a empezar.
#[tauri::command]
pub fn wipe(app: AppHandle, s: State) {
    for r in providers::rows(&s.prefs.read().unwrap()) {
        keys::remove(&r.base);
    }
    if login::on() {
        login::set(false);
    }
    s.mind.forget();
    for f in ["config.json", "models.json", "memory.json", "log/actions.jsonl", "update-new.json"] {
        let _ = std::fs::remove_file(folder().join(f));
    }
    app.restart();
}

#[derive(Deserialize)]
pub struct Stop {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    label: String,
}

/// El cursor de verdad recorre unos lugares de la propia ventana. No toca nada.
#[tauri::command]
pub async fn demo(app: AppHandle, window: WebviewWindow, stops: Vec<Stop>) -> Result<(), ()> {
    let k = window.scale_factor().unwrap_or(1.0);
    let o = window.inner_position().map_err(|_| ())?;
    let (ox, oy) = (o.x as f64 / k, o.y as f64 / k);
    let Some(first) = stops.first() else { return Ok(()) };
    let (x, y) = (ox + first.x - 130.0, oy + first.y + 90.0);
    session::on_main(&app, move |ui, _| ui.overlay.show(x, y, ""));
    tokio::time::sleep(Duration::from_millis(350)).await;
    for (i, p) in stops.into_iter().enumerate() {
        let to = Rect { x: ox + p.x, y: oy + p.y, w: p.w, h: p.h };
        session::on_main(&app, move |ui, _| ui.overlay.go(to, &p.label));
        tokio::time::sleep(Duration::from_millis(520)).await;
        let _ = window.emit("demo", i);
        tokio::time::sleep(Duration::from_millis(780)).await;
        // La ventana se pudo cerrar en el medio.
        if !window.is_visible().unwrap_or(false) {
            break;
        }
    }
    session::on_main(&app, |ui, _| ui.overlay.hide());
    Ok(())
}

/// Abre la barra con un pedido ya escrito: lo manda el usuario.
#[tauri::command]
pub fn draft(app: AppHandle, text: String) {
    session::open(&app);
    let _ = app.emit("draft", text);
}

#[tauri::command]
pub fn open_site(which: String) {
    let url = match which.as_str() {
        "llama" => "https://llama.app",
        "model" => "https://huggingface.co/nvidia/NVIDIA-Nemotron-3.5-Bolt-E4B-4GB",
        "omni" => "https://huggingface.co/ggml-org/LFM3-Omni-2B-GGUF",
        "license" => "https://www.apache.org/licenses/LICENSE-2.0",
        "site" => "https://lautaro005.github.io/benteveo/",
        "code" => "https://github.com/Lautaro005/benteveo",
        "report" => "https://github.com/Lautaro005/benteveo/issues",
        "changes" => "https://lautaro005.github.io/benteveo/changelog.html",
        _ => return,
    };
    let _ = std::process::Command::new("/usr/bin/open").arg(url).spawn();
}
