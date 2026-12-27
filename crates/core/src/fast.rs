//! Camino corto: pedidos directos que se resuelven sin modelo, en todos los idiomas.

use crate::{
    i18n::{LOCALES, Locale, detect},
    keys::Chord,
    text::{Norm, normalize},
    types::{Action, AppRef, Element, Role, Snapshot, VolumeCmd},
};
use regex::{Captures, Regex};

/// Encuentra una app instalada por su nombre en cualquier idioma.
pub trait Apps {
    fn find_app(&self, name: &str) -> Option<AppRef>;
}

pub struct Quick {
    pub steps: Vec<Action>,
    /// Lo que queda del pedido y necesita al modelo.
    pub rest: Option<String>,
    pub locale: &'static Locale,
}

pub fn parse(request: &str, snap: Option<&Snapshot>, apps: &dyn Apps, ui_lang: &str) -> Option<Quick> {
    let first = detect(request, ui_lang);
    let others = LOCALES.iter().filter(|l| l.code != first.code);
    std::iter::once(first).chain(others).find_map(|l| in_locale(request, snap, apps, l))
}

fn in_locale(request: &str, snap: Option<&Snapshot>, apps: &dyn Apps, l: &'static Locale) -> Option<Quick> {
    let norm = Norm::new(request);
    let end = l.fast.polite_end.find(&norm.text).map_or(norm.text.len(), |m| m.start());
    let mut at = l.fast.polite.find(&norm.text[..end]).map_or(0, |m| m.end());
    let mut steps = Vec::new();
    while at < end {
        // Primero entero: «buscá pan y queso en Google» es un solo pedido.
        if let Some(a) = one(&norm, at, end, snap, apps, l) {
            steps.push(a);
            at = end;
            break;
        }
        let cut = l.fast.then.find_iter(&norm.text[at..end]).find_map(|m| {
            // La pantalla ya no va a ser la misma después del primer paso.
            let s = if steps.is_empty() { snap } else { None };
            one(&norm, at, at + m.start(), s, apps, l).map(|a| (a, at + m.end()))
        });
        let Some((a, next)) = cut else { break };
        steps.push(a);
        at = next;
    }
    if steps.is_empty() {
        return None;
    }
    let rest = (at < end).then(|| norm.original(at, end).to_string()).filter(|r| !r.is_empty());
    Some(Quick { steps, rest, locale: l })
}

fn one(norm: &Norm, from: usize, to: usize, snap: Option<&Snapshot>, apps: &dyn Apps, l: &Locale) -> Option<Action> {
    let seg = norm.text[from..to].trim_end();
    let first = |key: &str| -> Option<Captures<'_>> { l.fast.list(key).iter().find_map(|r: &Regex| r.captures(seg)) };
    let raw = |c: &Captures, g: &str| c.name(g).map(|m| norm.original(from + m.start(), from + m.end()).to_string());

    if let Some((keys, _)) = l.fast.shortcuts.iter().find(|(_, r)| r.is_match(seg)) {
        return Some(Action::Key(keys.clone()));
    }
    if let Some(c) = first("volume_set") {
        let n: u32 = c["n"].parse().ok()?;
        return Some(Action::Volume(VolumeCmd::Set(n.min(100) as u8)));
    }
    for (key, cmd) in [("volume_up", VolumeCmd::Up), ("volume_down", VolumeCmd::Down), ("mute", VolumeCmd::Mute), ("unmute", VolumeCmd::Unmute)] {
        if first(key).is_some() {
            return Some(Action::Volume(cmd));
        }
    }
    if let Some(c) = first("search") {
        return Some(Action::Url(search_url(&raw(&c, "q")?)));
    }
    if let Some(u) = first("url").and_then(|c| raw(&c, "url")).and_then(|u| web_address(&u)) {
        return Some(Action::Url(u));
    }
    if let Some(app) = first("open").and_then(|c| apps.find_app(c.name("app")?.as_str())) {
        return Some(Action::Open(app.name));
    }
    // «Abrí la carpeta Facturas», y está a la vista.
    if let (Some(c), Some(s)) = (first("open"), snap)
        && let Some(e) = named(s, &c["app"], l)
    {
        return Some(if e.role == Role::File { Action::Double(e.n) } else { Action::Click(e.n) });
    }
    if let (Some(c), Some(s)) = (first("select"), snap)
        && let Some(e) = named(s, &c["label"], l)
    {
        return Some(Action::Click(e.n));
    }
    if let Some(app) = first("quit").and_then(|c| apps.find_app(c.name("app")?.as_str())) {
        return Some(Action::Quit(app.name));
    }
    if let (Some(c), Some(s)) = (first("click"), snap)
        && let Some(n) = unique_label(s, &c["label"])
    {
        return Some(Action::Click(n));
    }
    if let Some(c) = first("press")
        && let Some(k) = Chord::parse(&c["keys"])
        && (k.modified() || k.key.len() > 1)
    {
        return Some(Action::Key(c["keys"].to_string()));
    }
    None
}

/// El único archivo, fila o enlace que se llama así, aunque lo nombren sin la extensión.
fn named<'a>(s: &'a Snapshot, text: &str, l: &Locale) -> Option<&'a Element> {
    let mut want = text.trim();
    while let Some((w, rest)) = want.split_once(' ').filter(|(w, _)| l.nouns.iter().any(|n| n == w)) {
        debug_assert!(!w.is_empty());
        want = rest.trim_start();
    }
    let hits = |f: &dyn Fn(&str) -> bool| {
        let mut it = s.elements.iter().filter(|e| matches!(e.role, Role::File | Role::Row | Role::Link | Role::Tab) && !e.disabled && f(&normalize(&e.name)));
        let one = it.next()?;
        it.next().is_none().then_some(one)
    };
    hits(&|n| n == want).or_else(|| hits(&|n| n.rsplit_once('.').is_some_and(|(stem, _)| stem == want)))
}

/// Solo vale si hay un único elemento con ese nombre exacto.
fn unique_label(s: &Snapshot, label: &str) -> Option<u32> {
    let want = normalize(label);
    let mut hits = s.elements.iter().filter(|e| e.role.actionable() && !e.disabled && normalize(&e.name) == want);
    let one = hits.next()?;
    hits.next().is_none().then_some(one.n)
}

/// Dirección web si el texto lo parece (`wikipedia.org/wiki/Hornero`).
pub fn web_address(s: &str) -> Option<String> {
    let bare = s.strip_prefix("https://").or_else(|| s.strip_prefix("http://")).unwrap_or(s);
    let host = bare.split(['/', '?', '#']).next()?;
    let labels: Vec<&str> = host.split('.').collect();
    let ok = labels.len() >= 2
        && labels.iter().all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_alphanumeric() || c == '-'))
        && labels.last().is_some_and(|t| t.len() >= 2 && t.chars().all(|c| c.is_ascii_alphabetic()))
        && !["app", "pdf", "txt", "docx", "doc", "png", "jpg", "md", "csv", "xlsx", "zip", "html", "mp3", "mp4"].contains(labels.last().unwrap());
    ok.then(|| if s.starts_with("http") { s.to_string() } else { format!("https://{s}") })
}

pub fn search_url(q: &str) -> String {
    let mut out = String::from("https://www.google.com/search?q=");
    for b in q.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::Rect;

    struct Fake;
    impl Apps for Fake {
        fn find_app(&self, name: &str) -> Option<AppRef> {
            let all = [("Notes", ["notes", "notas", "notizen", "note"]), ("Safari", ["safari"; 4]), ("Calculator", ["calculator", "calculadora", "calculatrice", "calcolatrice"])];
            all.iter().find(|(_, n)| n.contains(&name)).map(|(n, _)| AppRef { name: n.to_string(), bundle: String::new(), path: String::new() })
        }
    }
    fn go(s: &str) -> (Vec<Action>, Option<String>) {
        parse(s, None, &Fake, "es").map_or((vec![], None), |q| (q.steps, q.rest))
    }
    fn open(s: &str) -> Vec<Action> {
        vec![Action::Open(s.into())]
    }

    #[test]
    fn abre_apps_en_todos_los_idiomas() {
        for s in [
            "Abrí Notas",
            "¿Podés abrir la app Notas, por favor?",
            "Open Notes please",
            "can you open the Notes app",
            "Abra o app Notas",
            "Ouvre Notes s'il te plaît",
            "Apri Note",
            "Öffne Notizen",
            "Mach Notizen auf",
        ] {
            assert_eq!(go(s), (open("Notes"), None), "{s}");
        }
    }

    #[test]
    fn volumen_y_atajos() {
        for s in ["subí el volumen", "turn up the volume", "aumente o volume", "augmente le son", "alza il volume", "mach lauter"] {
            assert_eq!(go(s).0, vec![Action::Volume(VolumeCmd::Up)], "{s}");
        }
        assert_eq!(go("Poné el volumen al 30%").0, vec![Action::Volume(VolumeCmd::Set(30))]);
        assert_eq!(go("set the volume to 45 percent").0, vec![Action::Volume(VolumeCmd::Set(45))]);
        for s in ["abrí una pestaña nueva", "new tab", "nova aba", "nouvel onglet", "nuova scheda", "neuer tab"] {
            assert_eq!(go(s).0, vec![Action::Key("cmd+t".into())], "{s}");
        }
        assert_eq!(go("apretá comando shift t").0, vec![Action::Key("comando shift t".into())]);
    }

    #[test]
    fn busca_conservando_el_texto() {
        assert_eq!(go("Buscá pan y queso en Google").0, vec![Action::Url("https://www.google.com/search?q=pan+y+queso".into())]);
        assert_eq!(go("Buscá «Añatuya» en internet").0, vec![Action::Url("https://www.google.com/search?q=A%C3%B1atuya".into())]);
        assert_eq!(go("search the web for ovenbird nests").0, vec![Action::Url("https://www.google.com/search?q=ovenbird+nests".into())]);
        assert_eq!(go("andá a wikipedia.org").0, vec![Action::Url("https://wikipedia.org".into())]);
    }

    #[test]
    fn empieza_lo_directo_y_deja_el_resto() {
        let (s, r) = go("Abrí Notas y creá una nota que diga pan y queso");
        assert_eq!((s, r.as_deref()), (open("Notes"), Some("creá una nota que diga pan y queso")));
        let (s, r) = go("Open Safari, then new tab");
        assert_eq!((s, r), (vec![Action::Open("Safari".into()), Action::Key("cmd+t".into())], None));
    }

    #[test]
    fn abre_lo_que_ya_se_ve() {
        let el = |n, role, name: &str| Element { n, at: 0, role, name: name.into(), value: None, rect: Rect::default(), selected: false, focused: false, disabled: false };
        let s = Snapshot {
            elements: vec![el(1, Role::File, "Facturas"), el(2, Role::File, "lista.txt"), el(3, Role::Link, "Opening hours"), el(4, Role::File, "Viaje"), el(5, Role::Row, "Viaje")],
            ..Default::default()
        };
        let one = |t: &str| parse(t, Some(&s), &Fake, "es").map(|q| q.steps);
        assert_eq!(one("Abrí la carpeta Facturas"), Some(vec![Action::Double(1)]));
        assert_eq!(one("Select the file lista.txt"), Some(vec![Action::Click(2)]));
        assert_eq!(one("abrí lista"), Some(vec![Action::Double(2)]));
        assert_eq!(one("Open opening hours"), Some(vec![Action::Click(3)]));
        // Hay dos: que decida el modelo.
        assert_eq!(one("abrí la carpeta Viaje"), None);
    }

    #[test]
    fn no_adivina() {
        for s in ["abrí la carpeta Documentos", "abrí el contrato.pdf", "tocá Enviar", "create a note about bread", "cerrá todo lo que no uso"] {
            assert!(parse(s, None, &Fake, "es").is_none(), "{s}");
        }
    }

    #[test]
    fn toca_solo_si_es_unico() {
        let el = |n, name: &str| Element { n, at: 0, role: Role::Button, name: name.into(), value: None, rect: Rect::default(), selected: false, focused: false, disabled: false };
        let mut s = Snapshot { elements: vec![el(1, "Atrás"), el(2, "Compartir")], ..Default::default() };
        assert_eq!(parse("tocá el botón compartir", Some(&s), &Fake, "es").unwrap().steps, vec![Action::Click(2)]);
        s.elements.push(el(3, "Compartir"));
        assert!(parse("tocá compartir", Some(&s), &Fake, "es").is_none());
    }
}
