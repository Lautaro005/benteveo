//! Índice de apps instaladas, con sus nombres en todos los idiomas de Benteveo.

use benteveo_core::{i18n::LOCALES, text::normalize, types::AppRef};
use objc2_app_kit::NSWorkspace;
use objc2_foundation::{NSString, NSURL};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

#[derive(Default)]
pub struct Index {
    apps: Vec<AppRef>,
    names: HashMap<String, usize>,
}

const LANGS: &[&str] = &["en", "es", "es_419", "es_ES", "pt", "pt_BR", "pt_PT", "fr", "it", "de", "Base"];

fn folders() -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = ["/Applications", "/System/Applications", "/System/Applications/Utilities", "/Applications/Utilities"].iter().map(PathBuf::from).collect();
    if let Some(h) = std::env::var_os("HOME") {
        v.push(Path::new(&h).join("Applications"));
    }
    v
}

fn bundles() -> Vec<PathBuf> {
    let mut out = vec![PathBuf::from("/System/Library/CoreServices/Finder.app"), PathBuf::from("/System/Cryptexes/App/System/Applications/Safari.app")];
    let list = |d: &Path| std::fs::read_dir(d).into_iter().flatten().flatten().map(|e| e.path()).collect::<Vec<_>>();
    for d in folders() {
        for p in list(&d) {
            if p.extension().is_some_and(|e| e == "app") {
                out.push(p);
            } else if p.is_dir() && p.extension().is_none() {
                out.extend(list(&p).into_iter().filter(|p| p.extension().is_some_and(|e| e == "app")));
            }
        }
    }
    out
}

/// `clave = "valor";` en los archivos viejos de texto.
fn from_strings(b: &[u8]) -> Vec<String> {
    let s = match b {
        [0xff, 0xfe, r @ ..] => String::from_utf16_lossy(&r.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes([c[0], c[1]])).collect::<Vec<_>>()),
        [0xfe, 0xff, r @ ..] => String::from_utf16_lossy(&r.as_chunks::<2>().0.iter().map(|c| u16::from_be_bytes([c[0], c[1]])).collect::<Vec<_>>()),
        _ => String::from_utf8_lossy(b).into_owned(),
    };
    s.lines().filter(|l| l.contains("CFBundleDisplayName") || l.contains("CFBundleName")).filter_map(|l| l.split_once('=')?.1.split('"').nth(1).map(str::to_string)).collect()
}

fn describe(path: &Path) -> Option<(AppRef, Vec<String>)> {
    let info = plist::Value::from_file(path.join("Contents/Info.plist")).ok()?;
    let d = info.as_dictionary()?;
    let s = |k: &str| d.get(k).and_then(|v| v.as_string()).filter(|s| !s.is_empty()).map(str::to_string);
    let bundle = s("CFBundleIdentifier")?;
    if d.get("LSBackgroundOnly").and_then(|v| v.as_boolean()) == Some(true) {
        return None;
    }
    let stem = path.file_stem()?.to_string_lossy().into_owned();
    let mut names = vec![stem.clone()];
    names.extend(s("CFBundleDisplayName"));
    names.extend(s("CFBundleName"));
    let res = path.join("Contents/Resources");
    if let Ok(t) = plist::Value::from_file(res.join("InfoPlist.loctable")) {
        for l in LANGS {
            let Some(t) = t.as_dictionary().and_then(|t| t.get(l)).and_then(|t| t.as_dictionary()) else { continue };
            names.extend(["CFBundleDisplayName", "CFBundleName"].iter().filter_map(|k| t.get(k)?.as_string().map(str::to_string)));
        }
    }
    for l in LANGS {
        let Ok(b) = std::fs::read(res.join(format!("{l}.lproj/InfoPlist.strings"))) else { continue };
        match plist::Value::from_reader(std::io::Cursor::new(&b)).ok().and_then(|v| v.into_dictionary()) {
            Some(t) => names.extend(["CFBundleDisplayName", "CFBundleName"].iter().filter_map(|k| t.get(k)?.as_string().map(str::to_string))),
            None => names.extend(from_strings(&b)),
        }
    }
    Some((AppRef { name: stem, bundle, path: path.to_string_lossy().into_owned() }, names))
}

impl Index {
    pub fn scan() -> Index {
        let all = bundles();
        let each = all.len().div_ceil(8).max(1);
        let found: Vec<_> = std::thread::scope(|s| {
            let jobs: Vec<_> = all.chunks(each).map(|c| s.spawn(move || c.iter().filter_map(|p| describe(p)).collect::<Vec<_>>())).collect();
            jobs.into_iter().flat_map(|j| j.join().unwrap_or_default()).collect()
        });
        let mut ix = Index::default();
        for (a, names) in found {
            if ix.apps.iter().any(|b| b.bundle == a.bundle) {
                continue;
            }
            let i = ix.apps.len();
            ix.apps.push(a);
            for n in names {
                ix.names.entry(normalize(&n)).or_insert(i);
            }
        }
        // Cómo se las nombra al hablar: «el navegador», «ajustes».
        for l in LOCALES.iter() {
            for (bundle, names) in &l.apps {
                let id = if bundle == "browser" { default_browser() } else { Some(bundle.clone()) };
                let Some(i) = id.and_then(|b| ix.apps.iter().position(|a| a.bundle == b)) else { continue };
                for n in names {
                    ix.names.entry(normalize(n)).or_insert(i);
                }
            }
        }
        ix
    }

    pub fn len(&self) -> usize {
        self.apps.len()
    }
    pub fn all(&self) -> &[AppRef] {
        &self.apps
    }
    pub fn is_empty(&self) -> bool {
        self.apps.is_empty()
    }

    pub fn find(&self, name: &str) -> Option<AppRef> {
        let q = normalize(name);
        let q = q.trim_end_matches(['.', '!', '?']).trim();
        if q.is_empty() {
            return None;
        }
        let i = self.names.get(q).copied().or_else(|| self.by_words(q)).or_else(|| self.close(q))?;
        self.apps.get(i).cloned()
    }

    /// «chrome» por «Google Chrome». Entre varias, la de nombre más corto.
    fn by_words(&self, q: &str) -> Option<usize> {
        if q.chars().count() < 4 {
            return None;
        }
        let want: Vec<&str> = q.split(' ').collect();
        self.names.iter().filter(|(n, _)| n.split(' ').collect::<Vec<_>>().windows(want.len()).any(|w| w == want)).min_by_key(|(n, _)| (n.len(), (*n).clone())).map(|(_, i)| *i)
    }

    /// Un error de tipeo.
    fn close(&self, q: &str) -> Option<usize> {
        if q.chars().count() < 5 || q.contains(' ') {
            return None;
        }
        let mut hits = self.names.iter().filter(|(n, _)| near(n, q)).map(|(_, i)| *i).collect::<Vec<_>>();
        hits.sort_unstable();
        hits.dedup();
        (hits.len() == 1).then(|| hits[0])
    }
}

/// A una letra de distancia.
fn near(a: &str, b: &str) -> bool {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    if a.len().abs_diff(b.len()) > 1 {
        return false;
    }
    let p = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let s = a[p..].iter().rev().zip(b[p..].iter().rev()).take_while(|(x, y)| x == y).count();
    (a.len() - p - s).max(b.len() - p - s) <= 1
}

pub fn default_browser() -> Option<String> {
    let u = NSURL::URLWithString(&NSString::from_str("https://example.com"))?;
    let app = NSWorkspace::sharedWorkspace().URLForApplicationToOpenURL(&u)?;
    let p = app.path()?.to_string();
    plist::Value::from_file(Path::new(&p).join("Contents/Info.plist")).ok()?.as_dictionary()?.get("CFBundleIdentifier")?.as_string().map(str::to_string)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encuentra_por_idioma_y_apodo() {
        let ix = Index::scan();
        assert!(ix.len() > 20);
        for (q, b) in [
            ("notas", "com.apple.Notes"),
            ("notes", "com.apple.Notes"),
            ("notizen", "com.apple.Notes"),
            ("finder", "com.apple.finder"),
            ("calculadora", "com.apple.calculator"),
            ("calculatrice", "com.apple.calculator"),
            ("safari", "com.apple.Safari"),
            ("ajustes", "com.apple.systempreferences"),
            ("configuracion", "com.apple.systempreferences"),
            ("calculadra", "com.apple.calculator"),
        ] {
            assert_eq!(ix.find(q).map(|a| a.bundle).as_deref(), Some(b), "{q}");
        }
        assert!(ix.find("navegador").is_some());
        for q in ["la carpeta de fotos del viaje", "compras", "primer correo"] {
            assert!(ix.find(q).is_none(), "{q}");
        }
    }
}
