//! Preferencias en `~/Library/Application Support/Benteveo/config.json`. Las claves no van acá:
//! están en el llavero del sistema.

use benteveo_core::{
    models::{Model, Server},
    safety::{Blocked, Risk},
};
use serde::{Deserialize, Serialize};
use std::{io::Write, os::unix::fs::OpenOptionsExt, path::PathBuf};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    pub shortcut: String,
    /// Idioma de la interfaz. Vacío: el del sistema.
    pub lang: Option<String>,
    pub theme: Theme,
    /// El que decide. Vacío: el mejor de los que corren en esta compu.
    pub model: Option<Model>,
    /// El que ubica cosas en la imagen. Vacío: el mismo, si sabe hacerlo.
    pub eyes: Option<Model>,
    /// Modelos que el usuario no quiere ver, como `servidor|modelo`.
    pub off: Vec<String>,
    /// Servidores compatibles con OpenAI que sumó el usuario.
    pub servers: Vec<Server>,
    /// Servicios de afuera donde el usuario ya aceptó mandar lo que hay en pantalla.
    pub agreed: Vec<String>,
    pub block_apps: Vec<Named>,
    pub block_sites: Vec<String>,
    /// De los que vienen bloqueados, los que el usuario sacó.
    pub unblock: Vec<String>,
    pub confirm: Confirm,
    pub cursor: Cursor,
    pub pace: Pace,
    pub memory: Memory,
    pub voice: Voice,
    pub welcome: Welcome,
    /// Preguntarle a GitHub una vez por día si salió una versión.
    pub updates: bool,
    /// Última vez que contestó, en segundos.
    pub update_looked: u64,
    /// La versión de la que ya se avisó en la barra.
    pub update_seen: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Memory {
    pub learn: bool,
    /// Mandarle a un modelo de afuera los datos que vienen al caso.
    pub outside: bool,
}
impl Default for Memory {
    fn default() -> Self {
        Memory { learn: true, outside: true }
    }
}

/// Cómo se escucha y cómo se contesta hablando.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Voice {
    /// `servidor|modelo` del que escucha. Vacío: el que decide, si escucha, u otro de esta compu.
    pub ear: Option<String>,
    /// Idioma en que habla el usuario. Vacío: se nota solo.
    pub lang: Option<String>,
    /// Empezar a escuchar al abrir la barra.
    pub open: bool,
    /// Vacío: contesta hablando si le hablaron y el modelo elegido tiene voz.
    pub read: Option<Read>,
    /// `mac:` y una voz del sistema, o `servidor|modelo#voz`. Vacío: la del modelo o, si no tiene, la del sistema.
    pub voice: Option<String>,
    pub speed: Speed,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Read {
    Never,
    /// Solo cuando el pedido se hizo hablando.
    Reply,
    Always,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Speed {
    Slow,
    #[default]
    Normal,
    Fast,
}
impl Speed {
    pub fn rate(self) -> f32 {
        match self {
            Speed::Slow => 0.85,
            Speed::Normal => 1.0,
            Speed::Fast => 1.25,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Named {
    pub id: String,
    pub name: String,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Pace {
    Calm,
    #[default]
    Normal,
    Fast,
}

impl Pace {
    /// Cuánto se ve venir el cursor antes de tocar.
    pub fn glide_ms(self) -> u64 {
        match self {
            Pace::Calm => 450,
            Pace::Normal => 180,
            Pace::Fast => 110,
        }
    }
}

/// Lo que se puede dejar de confirmar. Enviar, publicar, comprar, borrar, instalar, cambiar una
/// cuenta y escribir en la terminal no están acá a propósito: se confirman siempre.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Confirm {
    pub edit: bool,
    pub link: bool,
}
impl Default for Confirm {
    fn default() -> Self {
        Confirm { edit: true, link: true }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Cursor {
    pub big: bool,
    pub label: bool,
}
impl Default for Cursor {
    fn default() -> Self {
        Cursor { big: false, label: true }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Welcome {
    pub step: u8,
    pub done: bool,
}

impl Default for Prefs {
    fn default() -> Self {
        Prefs {
            shortcut: "Cmd+Shift+Space".into(),
            lang: None,
            theme: Theme::default(),
            model: None,
            eyes: None,
            off: vec![],
            servers: vec![],
            agreed: vec![],
            block_apps: vec![],
            block_sites: vec![],
            unblock: vec![],
            confirm: Confirm::default(),
            cursor: Cursor::default(),
            pace: Pace::default(),
            memory: Memory::default(),
            voice: Voice::default(),
            welcome: Welcome::default(),
            updates: true,
            update_looked: 0,
            update_seen: None,
        }
    }
}

pub fn folder() -> PathBuf {
    // Las pruebas usan otra carpeta, para no tocar las preferencias de nadie.
    if let Some(d) = std::env::var_os("BENTEVEO_HOME") {
        return d.into();
    }
    PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join("Library/Application Support/Benteveo")
}

/// Primero aparte y después se cambia: un corte no deja el archivo por la mitad.
pub fn write(name: &str, v: &impl Serialize) -> anyhow::Result<()> {
    std::fs::create_dir_all(folder())?;
    let tmp = folder().join(format!("{name}.tmp"));
    let _ = std::fs::remove_file(&tmp);
    // Solo lo puede leer el dueño de la sesión.
    let mut f = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&tmp)?;
    f.write_all(&serde_json::to_vec_pretty(v)?)?;
    Ok(std::fs::rename(tmp, folder().join(name))?)
}

pub fn read<T: serde::de::DeserializeOwned + Default>(name: &str) -> T {
    std::fs::read(folder().join(name)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

impl Prefs {
    pub fn load() -> Prefs {
        read("config.json")
    }
    pub fn save(&self) -> anyhow::Result<()> {
        write("config.json", self)
    }
    pub fn ui_lang(&self) -> String {
        self.lang.clone().unwrap_or_else(system_lang)
    }
    pub fn blocked(&self) -> Blocked {
        let mut b = Blocked::default();
        b.bundles.extend(self.block_apps.iter().map(|a| a.id.to_lowercase()));
        b.hosts.extend(self.block_sites.iter().cloned());
        b.bundles.retain(|x| !self.unblock.contains(x));
        b.hosts.retain(|x| !self.unblock.contains(x));
        b.free = [(self.confirm.edit, Risk::Edit), (self.confirm.link, Risk::Link)].into_iter().filter(|c| !c.0).map(|c| c.1).collect();
        b
    }
}

pub fn system_lang() -> String {
    system_langs().into_iter().next().unwrap_or("en".into())
}

/// Los idiomas que el usuario puso en macOS, en su orden.
pub fn system_langs() -> Vec<String> {
    objc2_foundation::NSLocale::preferredLanguages().iter().map(|s| s.to_string()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lo_bloqueado_se_puede_editar() {
        let mut p = Prefs { block_apps: vec![Named { id: "com.Mi.App".into(), name: "Mi app".into() }], block_sites: vec!["diario.example".into()], ..Default::default() };
        assert!(p.blocked().app("com.mi.app") && p.blocked().url("https://www.diario.example/x") && p.blocked().app("com.apple.passwords"));
        p.unblock.push("com.apple.passwords".into());
        assert!(!p.blocked().app("com.apple.passwords") && p.blocked().app("com.bitwarden.desktop"));
    }

    #[test]
    fn las_confirmaciones_graves_no_se_apagan() {
        let p: Prefs = serde_json::from_str(r#"{"confirm":{"edit":false,"terminal":false,"link":false,"buy":false,"send":false,"delete":false}}"#).unwrap();
        assert_eq!(p.blocked().free, [Risk::Edit, Risk::Link]);
    }
}
