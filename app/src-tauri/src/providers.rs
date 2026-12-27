//! En qué estado está cada proveedor, cómo se resuelve y qué modelos ofrece.

use crate::{
    keys,
    prefs::{self, Prefs},
    session::{Session, State},
};
use benteveo_core::{
    cli,
    fast::Apps,
    models::{Kind, Model, Server, Skills, Trouble},
    probe::{self, Trial},
};
use serde::Serialize;
use std::{collections::HashMap, process::Command, time::Duration};
use tauri::{AppHandle, Manager};

#[derive(Serialize, Clone)]
pub struct Row {
    pub base: String,
    pub kind: Kind,
    pub name: String,
    /// Quién recibe lo que se le manda.
    pub to: String,
    /// Corre en esta compu: nada de lo que ve sale de acá.
    pub local: bool,
    pub needs_key: bool,
    pub has_key: bool,
    /// Lo sumó el usuario.
    pub own: bool,
    pub agreed: bool,
    /// Se aceptó solo para ubicar en la imagen, que recibe menos.
    pub agreed_eyes: bool,
}

#[derive(Serialize, Clone)]
pub struct Provider {
    #[serde(flatten)]
    pub row: Row,
    pub state: &'static str,
    pub detail: String,
    pub models: Vec<ModelRow>,
}

#[derive(Serialize, Clone)]
pub struct ModelRow {
    pub slot: String,
    pub id: String,
    pub name: String,
    pub skills: Skills,
    pub trial: Option<Trial>,
    pub context: Option<u32>,
    pub loaded: bool,
    pub on: bool,
    /// Corre afuera aunque el programa esté en esta compu.
    pub away: bool,
}

pub fn name(s: &Server) -> String {
    match s.kind {
        Kind::Llama => "Llama",
        Kind::LmStudio => "LM Studio",
        Kind::Ollama => "Ollama",
        Kind::ClaudeCode => "Claude Code",
        Kind::Codex => "Codex",
        Kind::Anthropic => "Anthropic",
        Kind::OpenAi => "OpenAI",
        Kind::Gemini => "Gemini",
        Kind::CheaperInference => "CheaperInference",
        Kind::Custom => s.base.split("//").last().unwrap_or(&s.base),
    }
    .into()
}

/// La empresa detrás de cada servicio.
pub fn company(s: &Server) -> String {
    match s.kind {
        Kind::ClaudeCode | Kind::Anthropic => "Anthropic".into(),
        Kind::Codex | Kind::OpenAi => "OpenAI".into(),
        Kind::Gemini => "Google".into(),
        _ => name(s),
    }
}

/// Dónde se consigue lo que falta.
pub fn page(k: Kind) -> &'static str {
    match k {
        Kind::Llama => "https://llama.app",
        Kind::LmStudio => "https://lmstudio.ai/download",
        Kind::Ollama => "https://ollama.com/download",
        Kind::ClaudeCode => "https://claude.com/product/claude-code",
        Kind::Codex => "https://developers.openai.com/codex",
        Kind::Anthropic => "https://platform.claude.com/settings/keys",
        Kind::OpenAi => "https://platform.openai.com/api-keys",
        Kind::Gemini => "https://aistudio.google.com/apikey",
        Kind::CheaperInference => "https://www.cheaperinference.com",
        Kind::Custom => "",
    }
}

pub fn servers(p: &Prefs) -> Vec<Server> {
    let mut v: Vec<Server> = Server::local().into_iter().chain(p.servers.iter().cloned()).chain(Server::cloud()).collect();
    for s in &mut v {
        if s.needs_key() || s.kind == Kind::Custom {
            s.key = keys::get(&s.base);
        }
    }
    v
}

/// Con qué nombre se guarda que se aceptó un servicio solo para ubicar en la imagen.
pub fn for_eyes(base: &str) -> String {
    format!("{base}#eyes")
}

fn row(p: &Prefs, s: &Server) -> Row {
    Row {
        base: s.base.clone(),
        kind: s.kind,
        name: name(s),
        to: company(s),
        local: s.on_this_mac(),
        needs_key: s.needs_key(),
        has_key: s.key.is_some(),
        own: s.kind == Kind::Custom,
        agreed: p.agreed.contains(&s.base),
        agreed_eyes: p.agreed.contains(&for_eyes(&s.base)),
    }
}

pub fn rows(p: &Prefs) -> Vec<Row> {
    servers(p).iter().map(|s| row(p, s)).collect()
}

fn installed(s: &Session, k: Kind) -> bool {
    match k {
        Kind::Llama => s.mac.find_app("Llama").is_some_and(|a| a.bundle == "app.llama.Llama"),
        Kind::LmStudio => s.mac.find_app("LM Studio").is_some(),
        Kind::Ollama => s.mac.find_app("Ollama").is_some() || cli::find("ollama").is_some(),
        Kind::ClaudeCode => cli::find("claude").is_some(),
        Kind::Codex => cli::find("codex").is_some(),
        _ => true,
    }
}

pub fn trials() -> HashMap<String, Trial> {
    prefs::read("models.json")
}

pub async fn provider(app: &AppHandle, base: &str) -> Option<Provider> {
    let s: State<'_> = app.state();
    let p = s.prefs.read().unwrap().clone();
    let server = servers(&p).into_iter().find(|x| x.base == base)?;
    let (mut state, mut detail, mut found) = ("ready", String::new(), vec![]);
    if server.needs_key() && server.key.is_none() {
        state = "nokey";
    } else if !installed(&s, server.kind) {
        state = "missing";
    } else {
        match s.client().models(&server).await {
            Ok(l) if l.is_empty() => state = "empty",
            Ok(l) => found = l,
            Err(e) => {
                let t = Trouble::of(&e);
                state = match t {
                    Trouble::Offline => "off",
                    Trouble::BadKey => "badkey",
                    Trouble::Limit => "limit",
                    Trouble::NoLogin => "login",
                    Trouble::Missing => "missing",
                    _ => "error",
                };
                detail = t.to_string();
            }
        }
    }
    let known = trials();
    s.found.lock().unwrap().insert(server.base.clone(), found.clone());
    let models = found.iter().map(|m| model_row(m, &known, &p)).collect();
    Some(Provider { row: row(&p, &server), state, detail, models })
}

fn model_row(m: &Model, known: &HashMap<String, Trial>, p: &Prefs) -> ModelRow {
    let slot = m.slot();
    let trial = known.get(&slot).copied();
    ModelRow {
        skills: trial.map_or(m.skills, |t| t.skills),
        trial,
        context: m.context,
        id: m.id.clone(),
        name: m.name.clone(),
        loaded: m.loaded,
        away: m.server.away,
        on: !p.off.contains(&slot),
        slot,
    }
}

/// Un paso para que ande: abrir el programa, prender su servidor, iniciar sesión o ir a bajarlo.
pub async fn fix(app: &AppHandle, base: &str) -> Option<Provider> {
    let now = provider(app, base).await?;
    let open = |x: &str| drop(Command::new("/usr/bin/open").arg(x).spawn());
    match (now.state, now.row.kind) {
        ("off", Kind::LmStudio) => {
            // Abrir la app no prende su servidor: eso lo hace su propio programa de terminal.
            let lms = std::path::PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".lmstudio/bin/lms");
            if lms.is_file() { drop(Command::new(lms).args(["server", "start"]).spawn()) } else { drop(Command::new("/usr/bin/open").args(["-a", "LM Studio"]).spawn()) }
        }
        ("off", Kind::Llama) => drop(Command::new("/usr/bin/open").args(["-g", "-a", "Llama"]).spawn()),
        ("off", Kind::Ollama) => drop(Command::new("/usr/bin/open").args(["-g", "-a", "Ollama"]).spawn()),
        ("login", k) => sign_in(k),
        ("missing" | "nokey" | "badkey" | "limit", k) => open(page(k)),
        _ => return Some(now),
    }
    if now.state != "off" {
        return Some(now);
    }
    // Recién prendido tarda unos segundos en contestar.
    for _ in 0..20 {
        tokio::time::sleep(Duration::from_millis(500)).await;
        let p = provider(app, base).await?;
        if p.state != "off" {
            return Some(p);
        }
    }
    provider(app, base).await
}

/// La sesión se inicia en el programa oficial, en la Terminal. Benteveo no ve ninguna contraseña.
fn sign_in(k: Kind) {
    let Some(p) = cli::find(if k == Kind::Codex { "codex" } else { "claude" }) else { return };
    let line = format!("#!/bin/zsh -l\nclear\n'{}' {}\n", p.display(), if k == Kind::Codex { "login" } else { "auth login" });
    let f = std::env::temp_dir().join("benteveo-iniciar-sesion.command");
    use std::os::unix::fs::PermissionsExt;
    if std::fs::write(&f, line).is_ok() && std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o700)).is_ok() {
        let _ = Command::new("/usr/bin/open").arg(f).spawn();
    }
}

/// Prueba un modelo con datos inventados y guarda lo que mostró.
pub async fn try_model(app: &AppHandle, slot: &str) -> Result<ModelRow, String> {
    let s: State<'_> = app.state();
    let m = s.known(slot).await.ok_or("trouble_offline")?;
    let voice = tokio::task::spawn_blocking(voice).await.ok().flatten();
    match probe::run(&s.client(), &m, voice).await {
        Ok(t) => {
            let mut all = trials();
            all.insert(slot.into(), t);
            let _ = prefs::write("models.json", &all);
            let p = s.prefs.read().unwrap().clone();
            Ok(model_row(&m, &all, &p))
        }
        Err(e) => {
            let t = Trouble::of(&e);
            let l = benteveo_core::i18n::locale(&s.prefs.read().unwrap().ui_lang());
            Err(l.ui(t.key(), &[("x", &t.to_string())]))
        }
    }
}

/// Una frase dicha por la voz del sistema, para saber si el modelo escucha. No usa el micrófono.
fn voice() -> Option<Vec<u8>> {
    let f = std::env::temp_dir().join("benteveo-prueba.wav");
    let ok = Command::new("/usr/bin/say").arg("-o").arg(&f).args(["--data-format=LEI16@16000", probe::SPOKEN]).status().ok()?.success();
    let b = std::fs::read(&f).ok();
    let _ = std::fs::remove_file(f);
    b.filter(|_| ok)
}

/// `http://` solo en la red propia: afuera, lo que se manda viajaría a la vista de cualquiera.
pub fn address(text: &str) -> Result<String, &'static str> {
    let t = text.trim();
    let (scheme, rest) = t.split_once("://").unwrap_or((if home(t) { "http" } else { "https" }, t));
    let rest = rest.trim_end_matches('/').trim_end_matches("/chat/completions").trim_end_matches("/v1").trim_end_matches('/');
    if rest.is_empty() || rest.starts_with([':', '/']) || rest.contains([' ', '@', '?', '#', '"', '|']) || !matches!(scheme, "http" | "https") {
        return Err("server_bad");
    }
    if scheme == "http" && !home(rest) { Err("server_http") } else { Ok(format!("{scheme}://{rest}")) }
}

fn home(host: &str) -> bool {
    let h = host.split('/').next().unwrap_or("");
    let h = h.rsplit_once(':').map_or(h, |x| x.0);
    let n: Vec<u8> = h.split('.').filter_map(|x| x.parse().ok()).collect();
    let private = n.len() == 4
        && h.split('.').count() == 4
        && (n[0] == 127 || n[0] == 10 || (n[0] == 192 && n[1] == 168) || (n[0] == 172 && (16..32).contains(&n[1])) || (n[0] == 100 && (64..128).contains(&n[1])));
    private || h == "localhost" || h == "[::1]" || h.ends_with(".local")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn direcciones_de_servidores() {
        for (a, b) in [
            ("localhost:8080/v1/", "http://localhost:8080"),
            ("192.168.1.20:8000", "http://192.168.1.20:8000"),
            ("https://ia.ejemplo.com/v1/chat/completions", "https://ia.ejemplo.com"),
            ("ia.ejemplo.com", "https://ia.ejemplo.com"),
        ] {
            assert_eq!(address(a).as_deref(), Ok(b), "{a}");
        }
        assert_eq!(address("http://ia.ejemplo.com"), Err("server_http"));
        assert_eq!(address("http://127.0.0.1.malo.com"), Err("server_http"));
        for bad in ["", "ftp://x", "https://user@x.com", "https://"] {
            assert_eq!(address(bad), Err("server_bad"), "{bad}");
        }
    }
}
