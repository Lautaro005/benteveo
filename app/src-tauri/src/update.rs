//! Actualizaciones: busca si salió una versión, la arma en segundo plano y la cambia al reiniciar.
//! El trabajo lo hace el `install.sh` de la versión nueva. Acá se lo lanza y se cuenta cómo va.

use crate::{
    prefs::{folder, read, write},
    session::{self, Session, State},
    tray, windows,
};
use benteveo_core::{
    i18n::locale,
    update::{self, Release, Source},
};
use serde::{Deserialize, Serialize};
use std::{
    path::PathBuf,
    process::{Command, Stdio},
    sync::Mutex,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tauri::{AppHandle, Emitter, Manager};
use tokio::io::{AsyncBufReadExt, BufReader};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const INSTALL: &str = "curl -fsSL https://lautaro005.github.io/benteveo/install.sh | sh";
const DAY: u64 = 24 * 60 * 60;
/// La versión nueva que ya se conoce, para no volver a preguntar en cada arranque.
const KEPT: &str = "update-new.json";
/// Lo que deja escrito el instalador al terminar.
const RESULT: &str = "update.json";

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Stage {
    #[default]
    Idle,
    Looking,
    /// Ya es la última.
    Current,
    /// Todavía no se publicó ninguna.
    None,
    Offline,
    New,
    Get,
    Build,
    /// Armada: falta reiniciar.
    Ready,
    Failed,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct View {
    stage: Stage,
    version: String,
    notes: String,
    /// De 0 a 100, mientras se arma.
    done: u8,
    /// Por qué no se pudo: una palabra de las que usa el instalador.
    error: Option<String>,
    /// Gigas que faltan, cuando el problema es el espacio.
    gigas: Option<u32>,
    /// Este arranque es el primero con la versión nueva.
    updated: bool,
}

#[derive(Default)]
pub struct Updates {
    view: Mutex<View>,
    job: Mutex<Option<u32>>,
}

#[derive(Default, Serialize, Deserialize)]
struct Kept {
    version: String,
    notes: String,
}

#[derive(Default, Deserialize)]
struct Done {
    ok: bool,
    version: String,
    error: String,
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

fn work() -> PathBuf {
    PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join("Library/Caches/Benteveo/build")
}

/// La versión que quedó armada y sin poner.
fn ready() -> Option<String> {
    let v = std::fs::read_to_string(work().join("ready/version")).ok()?;
    (update::newer(VERSION, &v) && work().join("ready/Benteveo.app").is_dir()).then_some(v)
}

/// La carpeta donde está esta app, para que la nueva quede en el mismo lugar.
fn place() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let app = exe.ancestors().nth(3)?;
    app.ends_with("Benteveo.app").then(|| app.parent().map(PathBuf::from))?
}

fn source() -> Source {
    // Para probar una actualización entera sin publicar nada. Solo acepta esta misma compu.
    std::env::var("BENTEVEO_UPDATES").ok().and_then(|b| Source::local(&b)).unwrap_or_default()
}

/// Qué mostrar al arrancar, según lo que dejó el instalador y lo que ya se sabía.
fn first(done: Option<Done>, kept: Kept, ready: Option<String>) -> View {
    let notes = |v: &str| if kept.version == v { kept.notes.clone() } else { String::new() };
    let failed = done.as_ref().filter(|d| !d.ok).map(|d| d.error.clone());
    if let Some(d) = done
        && d.ok
        && d.version == VERSION
    {
        return View { stage: Stage::Current, notes: notes(VERSION), version: d.version, updated: true, ..View::default() };
    }
    if let Some(v) = ready {
        return View { stage: Stage::Ready, notes: notes(&v), version: v, error: failed, ..View::default() };
    }
    if !update::newer(VERSION, &kept.version) {
        return View::default();
    }
    let stage = if failed.is_some() { Stage::Failed } else { Stage::New };
    View { stage, version: kept.version, notes: kept.notes, error: failed, ..View::default() }
}

pub fn start(app: &AppHandle) {
    let file = folder().join(RESULT);
    let done: Option<Done> = std::fs::read(&file).ok().and_then(|b| serde_json::from_slice(&b).ok());
    let _ = std::fs::remove_file(&file);
    let asked = done.is_some();
    let s: State = app.state();
    *s.updates.view.lock().unwrap() = first(done, read(KEPT), ready());
    if asked {
        // Se reinició desde ahí: vuelve al mismo lugar y cuenta cómo salió.
        windows::open(app, "settings", "about");
    }
    tauri::async_runtime::spawn(watch(app.clone()));
}

/// Una vez por día, y nunca antes de terminar la bienvenida.
async fn watch(app: AppHandle) {
    tokio::time::sleep(Duration::from_secs(20)).await;
    loop {
        let due = {
            let s: State = app.state();
            let p = s.prefs.read().unwrap();
            p.updates && p.welcome.done && now().saturating_sub(p.update_looked) >= DAY
        };
        if due {
            look(&app, false).await;
        }
        tokio::time::sleep(Duration::from_secs(60 * 60)).await;
    }
}

impl Updates {
    /// La versión nueva de la que todavía no se avisó en la barra.
    pub fn news(&self, seen: Option<&str>) -> Option<String> {
        let v = self.view.lock().unwrap();
        (v.stage == Stage::New && seen != Some(&v.version)).then(|| v.version.clone())
    }

    /// Para el menú: hay una nueva, esté o no armada.
    pub fn waiting(&self) -> Option<String> {
        let v = self.view.lock().unwrap();
        matches!(v.stage, Stage::New | Stage::Ready | Stage::Failed).then(|| v.version.clone())
    }

    /// Al salir no queda nada compilando.
    pub fn stop(&self) {
        if let Some(p) = self.job.lock().unwrap().take() {
            let _ = Command::new("/bin/kill").args(["-TERM", "--", &format!("-{p}")]).status();
        }
    }

    fn working(&self) -> bool {
        matches!(self.view.lock().unwrap().stage, Stage::Looking | Stage::Get | Stage::Build)
    }
}

fn shown(s: &Session) -> View {
    let mut v = s.updates.view.lock().unwrap().clone();
    let l = locale(&s.prefs.read().unwrap().ui_lang());
    v.notes = update::notes_in(&v.notes, &l.name);
    v
}

fn change(app: &AppHandle, f: impl FnOnce(&mut View)) {
    let s: State = app.state();
    let before = s.updates.waiting();
    f(&mut s.updates.view.lock().unwrap());
    let _ = app.emit("update", shown(&s));
    if before != s.updates.waiting() {
        tray::refresh(app);
        let _ = app.emit("status", s.status());
    }
}

async fn look(app: &AppHandle, asked: bool) {
    let s: State = app.state();
    if s.updates.working() || s.updates.view.lock().unwrap().stage == Stage::Ready {
        return;
    }
    let old = s.updates.view.lock().unwrap().clone();
    if asked {
        change(app, |v| *v = View { stage: Stage::Looking, ..View::default() });
    }
    let found = source().latest().await;
    if found.is_ok() {
        let mut p = s.prefs.write().unwrap();
        p.update_looked = now();
        let _ = p.save();
    }
    match found {
        Ok(Some(Release { version, notes })) if update::newer(VERSION, &version) => {
            let _ = write(KEPT, &Kept { version: version.clone(), notes: notes.clone() });
            change(app, |v| *v = View { stage: Stage::New, version, notes, ..View::default() });
        }
        Ok(r) if asked => change(app, |v| *v = View { stage: if r.is_some() { Stage::Current } else { Stage::None }, ..View::default() }),
        Ok(_) => {}
        Err(e) => {
            session::log(serde_json::json!({"kind": "update", "error": benteveo_core::text::clip(&format!("{e:#}"), 200)}));
            // Lo que ya se sabía sigue valiendo: sin conexión no desaparece la versión nueva.
            if asked {
                change(app, |v| *v = if old.version.is_empty() || old.updated { View { stage: Stage::Offline, ..View::default() } } else { View { error: Some("offline".into()), ..old } });
            }
        }
    }
}

#[tauri::command]
pub fn update_state(s: State) -> View {
    shown(&s)
}

#[tauri::command]
pub async fn update_look(app: AppHandle) {
    look(&app, true).await;
}

/// Ya se avisó en la barra: no se repite.
#[tauri::command]
pub fn update_seen(app: AppHandle, s: State) {
    if let Some(v) = s.updates.waiting() {
        let mut p = s.prefs.write().unwrap();
        p.update_seen = Some(v);
        let _ = p.save();
    }
    let _ = app.emit("status", s.status());
}

#[tauri::command]
pub fn update_start(app: AppHandle, s: State) {
    let version = {
        let v = s.updates.view.lock().unwrap();
        if !matches!(v.stage, Stage::New | Stage::Failed) {
            return;
        }
        v.version.clone()
    };
    change(&app, |v| (v.stage, v.done, v.error, v.gigas) = (Stage::Get, 0, None, None));
    tauri::async_runtime::spawn(async move {
        let r = build(&app, &version).await;
        app.state::<Session>().updates.job.lock().unwrap().take();
        change(&app, |v| match r {
            Ok(()) => v.stage = Stage::Ready,
            Err(e) => {
                let (word, n) = e.split_once(' ').unwrap_or((&e, ""));
                (v.stage, v.error, v.gigas) = (Stage::Failed, Some(word.into()), n.parse().ok());
            }
        });
    });
}

async fn build(app: &AppHandle, version: &str) -> Result<(), String> {
    let text = source().installer(version).await.map_err(|_| "offline")?;
    let file = work().join("update.sh");
    std::fs::create_dir_all(work()).and_then(|_| std::fs::write(&file, text)).map_err(|_| "other")?;
    // Con menos prioridad que el resto: mientras tanto se sigue usando la compu.
    let mut c = tokio::process::Command::new("/usr/bin/nice");
    c.args(["-n", "10", "/bin/sh"]).arg(&file).args(["--prepare", "--version", version]).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).process_group(0);
    let mut child = c.spawn().map_err(|_| "other")?;
    *app.state::<Session>().updates.job.lock().unwrap() = child.id();
    let mut lines = BufReader::new(child.stdout.take().ok_or("other")?).lines();
    let mut end = Err("other".to_string());
    while let Ok(Some(l)) = lines.next_line().await {
        match l.split_once(' ').unwrap_or((&l, "")) {
            ("@build", n) => change(app, |v| (v.stage, v.done) = (Stage::Build, n.parse().unwrap_or(v.done).min(100))),
            ("@ready", _) => end = Ok(()),
            ("@fail", why) => end = Err(why.to_string()),
            _ => {}
        }
    }
    let ok = child.wait().await.is_ok_and(|s| s.success());
    if ok && end.is_ok() && ready().as_deref() == Some(version) { Ok(()) } else { Err(end.err().unwrap_or("other".into())) }
}

/// Cierra esta versión y deja al instalador poniendo la nueva, que se abre sola.
#[tauri::command]
pub fn update_restart(app: AppHandle, s: State) -> Result<(), &'static str> {
    if s.current().is_some() {
        return Err("updates_busy");
    }
    if ready().is_none() {
        return Err("updates_failed");
    }
    use std::os::unix::process::CommandExt;
    let mut c = Command::new("/bin/sh");
    c.arg(work().join("ready/install.sh")).args(["--finish", "--wait-pid", &std::process::id().to_string()]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).process_group(0);
    if let Some(d) = place() {
        c.env("BENTEVEO_DEST", d);
    }
    c.spawn().map_err(|_| "updates_failed")?;
    app.exit(0);
    Ok(())
}

/// Una actualización de punta a punta sin nadie delante: busca, arma, y deja al instalador cambiándola.
pub async fn rehearse(app: &AppHandle) -> serde_json::Value {
    let s: State = app.state();
    let t0 = std::time::Instant::now();
    let before = s.status();
    look(app, true).await;
    let found = shown(&s);
    update_start(app.clone(), app.state());
    let mut seen: Vec<(String, u64)> = vec![];
    let mut last = shown(&s);
    while t0.elapsed() < Duration::from_secs(600) {
        last = shown(&s);
        let now = format!("{:?} {}", last.stage, last.done);
        if seen.last().is_none_or(|x| x.0 != now) {
            seen.push((now, t0.elapsed().as_millis() as u64));
        }
        if !matches!(last.stage, Stage::Get | Stage::Build) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let restart = update_restart(app.clone(), app.state());
    serde_json::json!({"from": VERSION, "status": before, "found": found, "steps": seen, "end": last, "restart": restart.err()})
}

/// Copia el comando para instalar, cuando falta algo que solo se puede sumar desde la Terminal.
#[tauri::command]
pub fn update_copy() -> bool {
    use std::io::Write;
    let run = || -> std::io::Result<()> {
        let mut c = Command::new("/usr/bin/pbcopy").stdin(Stdio::piped()).spawn()?;
        c.stdin.take().expect("entrada").write_all(INSTALL.as_bytes())?;
        c.wait().map(|_| ())
    };
    run().is_ok()
}

#[tauri::command]
pub fn update_log() {
    let _ = Command::new("/usr/bin/open").args(["-e"]).arg(work().join("log.txt")).spawn();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kept(v: &str) -> Kept {
        Kept { version: v.into(), notes: "- Algo".into() }
    }
    fn done(ok: bool, version: &str, error: &str) -> Option<Done> {
        Some(Done { ok, version: version.into(), error: error.into() })
    }

    #[test]
    fn al_arrancar_cuenta_como_salio() {
        let v = first(done(true, VERSION, ""), kept(VERSION), None);
        assert!(v.updated && v.stage == Stage::Current && v.notes == "- Algo");
        // Si no se pudo poner, sigue lista y dice por qué.
        let v = first(done(false, "99.0.0", "swap"), kept("99.0.0"), Some("99.0.0".into()));
        assert!(v.stage == Stage::Ready && v.error.as_deref() == Some("swap") && !v.updated);
        // Si la nueva no abrió, vuelve a ofrecerla.
        let v = first(done(false, "99.0.0", "start"), kept("99.0.0"), None);
        assert!(v.stage == Stage::Failed && v.version == "99.0.0");
    }

    #[test]
    fn recuerda_la_version_que_ya_encontro() {
        assert_eq!(first(None, kept("99.0.0"), None).stage, Stage::New);
        assert_eq!(first(None, kept("99.0.0"), Some("99.0.0".into())).stage, Stage::Ready);
        // Actualizada por otro lado, o algo raro guardado.
        assert_eq!(first(None, kept(VERSION), None).stage, Stage::Idle);
        assert_eq!(first(None, kept("99.0.0; ls"), None).stage, Stage::Idle);
        assert_eq!(first(None, Kept::default(), None).stage, Stage::Idle);
    }

    #[test]
    fn avisa_una_vez_por_version() {
        let u = Updates::default();
        assert_eq!((u.news(None), u.waiting()), (None, None));
        *u.view.lock().unwrap() = first(None, kept("99.0.0"), None);
        assert_eq!(u.news(None).as_deref(), Some("99.0.0"));
        assert_eq!(u.news(Some("99.0.0")), None);
        assert_eq!(u.news(Some("98.0.0")).as_deref(), Some("99.0.0"));
        assert_eq!(u.waiting().as_deref(), Some("99.0.0"));
    }
}
