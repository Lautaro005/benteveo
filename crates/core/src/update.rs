//! Versiones publicadas: cuál es la última y qué trae. Es un pedido a GitHub sin ningún dato del usuario.

use anyhow::{Context, Result, bail};
use serde::Deserialize;
use std::time::Duration;

pub const REPO: &str = "Lautaro005/benteveo";
const API: &str = "https://api.github.com";
const RAW: &str = "https://raw.githubusercontent.com";

#[derive(Clone, Debug, PartialEq)]
pub struct Release {
    /// Sin la «v».
    pub version: String,
    /// Las novedades, en Markdown y en varios idiomas.
    pub notes: String,
}

#[derive(Deserialize)]
struct Latest {
    tag_name: String,
    #[serde(default)]
    body: Option<String>,
}

/// `1.2.3`, y nada más: la versión termina en una dirección y en un comando.
pub fn parse(v: &str) -> Option<[u32; 3]> {
    let mut parts = v.strip_prefix('v').unwrap_or(v).split('.');
    let mut n = || {
        let p = parts.next()?;
        (p.len() <= 5 && !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit())).then(|| p.parse().ok())?
    };
    let v = [n()?, n()?, n()?];
    parts.next().is_none().then_some(v)
}

pub fn newer(than: &str, v: &str) -> bool {
    matches!((parse(than), parse(v)), (Some(a), Some(b)) if b > a)
}

/// De unas novedades con un título `### Idioma` por idioma, las de este. Si no está, las primeras.
pub fn notes_in(notes: &str, name: &str) -> String {
    let mut parts: Vec<(&str, Vec<&str>)> = vec![];
    for l in notes.lines() {
        match l.strip_prefix("### ") {
            Some(t) => parts.push((t.trim(), vec![])),
            None if l.trim() == "---" => break,
            None => match parts.last_mut() {
                Some(p) => p.1.push(l),
                None if !l.trim().is_empty() => parts.push(("", vec![l])),
                None => {}
            },
        }
    }
    let text = parts.iter().find(|p| p.0.eq_ignore_ascii_case(name)).or(parts.first()).map_or(String::new(), |p| p.1.join("\n"));
    text.trim().to_string()
}

pub struct Source {
    http: reqwest::Client,
    api: String,
    raw: String,
}

impl Default for Source {
    fn default() -> Self {
        Source::at(API, RAW)
    }
}

impl Source {
    /// Para las pruebas: otro servidor, que solo puede estar en esta misma compu.
    pub fn local(base: &str) -> Option<Source> {
        let port = base.strip_prefix("http://127.0.0.1:")?;
        (!port.is_empty() && port.len() <= 5 && port.bytes().all(|b| b.is_ascii_digit())).then(|| Source::at(base, base))
    }

    fn at(api: &str, raw: &str) -> Source {
        let http = reqwest::Client::builder().user_agent("Benteveo").connect_timeout(Duration::from_secs(8)).timeout(Duration::from_secs(20)).build().expect("cliente http");
        Source { http, api: api.into(), raw: raw.into() }
    }

    /// La última versión publicada. `None`: todavía no hay ninguna.
    pub async fn latest(&self) -> Result<Option<Release>> {
        let r = self.http.get(format!("{}/repos/{REPO}/releases/latest", self.api)).header("Accept", "application/vnd.github+json").send().await?;
        if r.status().as_u16() == 404 {
            return Ok(None);
        }
        let l: Latest = serde_json::from_str(&r.error_for_status()?.text().await?).context("respuesta de GitHub")?;
        let version = l.tag_name.strip_prefix('v').unwrap_or(&l.tag_name).to_string();
        if parse(&version).is_none() {
            bail!("versión inválida: {}", crate::text::clip(&version, 40));
        }
        Ok(Some(Release { version, notes: l.body.unwrap_or_default().replace('\r', "") }))
    }

    /// El instalador tal como quedó en esa versión.
    pub async fn installer(&self, version: &str) -> Result<String> {
        if parse(version).is_none() {
            bail!("versión inválida");
        }
        let s = self.http.get(format!("{}/{REPO}/v{version}/install.sh", self.raw)).send().await?.error_for_status()?.text().await?;
        // Una página de error o una descarga cortada no se ejecutan.
        if !s.starts_with("#!/bin/sh\n") || !s.trim_end().ends_with("# fin") {
            bail!("el instalador llegó incompleto");
        }
        Ok(s)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compara_versiones() {
        assert!(newer("0.1.0", "0.1.1") && newer("0.9.0", "0.10.0") && newer("0.10.3", "1.0.0") && newer("0.1.0", "v0.2.0"));
        assert!(!newer("0.2.0", "0.2.0") && !newer("0.2.0", "0.1.9"));
        for bad in ["", "1", "1.2", "1.2.3.4", "1.2.x", "1.2.3; rm -rf ~", "1.2.3/../x", "0.1.0-beta", "1..2", "+1.2.3", "v"] {
            assert_eq!(parse(bad), None, "{bad}");
            assert!(!newer("0.1.0", bad));
        }
    }

    #[test]
    fn separa_las_novedades_por_idioma() {
        let n = "### English\n\n- Voice\n- Memory\n\n### Español\n\n- Voz\n- Memoria\n\n---\n\nInstall from a terminal";
        assert_eq!(notes_in(n, "Español"), "- Voz\n- Memoria");
        assert_eq!(notes_in(n, "English"), "- Voice\n- Memory");
        assert_eq!(notes_in(n, "Deutsch"), "- Voice\n- Memory");
        assert_eq!(notes_in("- Un arreglo", "Español"), "- Un arreglo");
        assert_eq!(notes_in("", "Español"), "");
    }

    #[test]
    fn las_pruebas_solo_usan_esta_compu() {
        assert!(Source::local("http://127.0.0.1:4000").is_some());
        for bad in ["http://127.0.0.1.malo.com", "http://malo.com:80", "https://127.0.0.1:1", "http://127.0.0.1:", "http://127.0.0.1:80/x", "http://127.0.0.1:80@malo.com"] {
            assert!(Source::local(bad).is_none(), "{bad}");
        }
    }
}
