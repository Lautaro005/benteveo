//! Camino corto: pedidos directos que se resuelven sin modelo, en todos los idiomas.

use crate::{
    i18n::{LOCALES, Locale, detect},
    keys::Chord,
    memory::APPS,
    text::{Norm, normalize},
    types::{Action, AppRef, Element, Role, Snapshot, VolumeCmd},
};
use regex::{Captures, Regex};

/// Encuentra una app instalada por su nombre en cualquier idioma.
pub trait Apps {
    fn find_app(&self, name: &str) -> Option<AppRef>;
    /// Solo si la nombra entera: sin completar ni corregir.
    fn exact_app(&self, name: &str) -> Option<AppRef> {
        self.find_app(name)
    }
    /// Las instaladas que sirven para un tema de `topics.json`. Una sola si se sabe cuál usa.
    fn apps_for(&self, _topic: &str) -> Vec<AppRef> {
        vec![]
    }
    /// Nombres de instaladas que se parecen a uno que no está.
    fn similar(&self, _name: &str) -> Vec<String> {
        vec![]
    }
}

pub struct Quick {
    pub steps: Vec<Action>,
    /// Lo que queda del pedido y necesita al modelo.
    pub rest: Option<String>,
    /// Hay más de una app para esto y no se sabe cuál usa: se pregunta.
    pub which: Vec<String>,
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
        return other_app(&norm, at, end, snap?, apps, l);
    }
    let rest = (at < end).then(|| norm.original(at, end).to_string()).filter(|r| !r.is_empty());
    Some(Quick { steps, rest, which: vec![], locale: l })
}

/// El pedido es de otra app, aunque no diga «abrí»: «Apple Music», «usá Spotify», «poné música». Se
/// decide antes de que el modelo mire la ventana de adelante, donde siempre hay algo parecido para
/// tocar. Solo lo que no deja dudas: el resto lo decide el modelo, con la pista de `elsewhere`.
fn other_app(norm: &Norm, at: usize, end: usize, snap: &Snapshot, apps: &dyn Apps, l: &'static Locale) -> Option<Quick> {
    let seg = norm.text[at..end].trim_end_matches([' ', '.', '!', '?']);
    let quick = |a: AppRef, rest: Option<String>| Quick { steps: vec![Action::Open(a.name)], rest, which: vec![], locale: l };
    let first = |key: &str| l.fast.list(key).iter().find_map(|r| r.captures(seg));
    // Algo a la vista se llama así: puede estar hablando de eso.
    let seen = |name: &str| snap.elements.iter().any(|e| normalize(&e.name) == name);
    if let Some(c) = first("music") {
        let all = norm.original(at, end).to_string();
        if let Some(name) = c.name("app") {
            return apps.exact_app(name.as_str()).filter(|a| a.bundle != snap.bundle).map(|a| quick(a, Some(all)));
        }
        if is_for("music", snap) || (is_for("web", snap) && snap.url.as_deref().is_some_and(plays)) {
            return None;
        }
        let mut found = apps.apps_for("music");
        return match found.len() {
            0 => None,
            1 => Some(quick(found.remove(0), Some(all))),
            _ => Some(Quick { steps: vec![], rest: None, which: found.into_iter().map(|a| a.name).collect(), locale: l }),
        };
    }
    if !seen(seg)
        && let Some(a) = apps.exact_app(seg)
    {
        return Some(quick(a, None));
    }
    // «Mostrame las notas» puede ser cualquier nota: con estos verbos, solo un nombre que no sea una palabra común.
    let name = first("use")?.name("app")?.as_str();
    if seen(name) || LOCALES.iter().any(|l| l.mind.topics.values().any(|(_, w)| w.iter().any(|w| w == name))) {
        return None;
    }
    apps.exact_app(name).map(|a| quick(a, None))
}

fn is_for(topic: &str, snap: &Snapshot) -> bool {
    APPS.get(topic).is_some_and(|v| v.contains(&snap.bundle.to_lowercase()))
}

/// Una página para escuchar música.
fn plays(url: &str) -> bool {
    let host = url.split("://").last().unwrap_or(url).split('/').next().unwrap_or("");
    ["youtube", "spotify", "music", "soundcloud", "deezer", "tidal", "bandcamp"].iter().any(|s| host.contains(s))
}

/// «Abrí X», y no hay ninguna app ni nada a la vista que se llame así. Puede ser un sitio o algo que
/// se ve en otro idioma: lo decide el modelo, y `astray` nota si toca cualquier cosa.
pub fn missing(request: &str, snap: &Snapshot, apps: &dyn Apps, l: &Locale) -> Option<String> {
    // En un navegador, buscarlo es abrirlo.
    if is_for("web", snap) {
        return None;
    }
    let n = Norm::new(request.trim().trim_end_matches(['.', '!']));
    let at = l.fast.polite.find(&n.text).map_or(0, |m| m.end());
    let m = l.fast.list("open").iter().find_map(|r| r.captures(&n.text[at..]))?.name("app")?;
    let name = n.original(at + m.start(), at + m.end()).to_string();
    // Un nombre propio, corto. «Abrí una pestaña», «abrí el último mail» son otra cosa.
    let proper = name.split_whitespace().count() < 4 && name.split_whitespace().all(|w| w.starts_with(char::is_uppercase));
    let seen = |x: &str| normalize(x).contains(m.as_str());
    (proper && apps.find_app(m.as_str()).is_none() && !snap.elements.iter().any(|e| seen(&e.name)) && !snap.commands.iter().any(|c| seen(&c.name))).then_some(name)
}

/// El paso no abre lo que se pidió: escribe, toca un botón o elige una opción que no se le parece.
pub fn astray(name: &str, a: &Action, snap: &Snapshot) -> bool {
    let start = |s: &str| normalize(s).chars().take(4).collect::<String>();
    match a {
        Action::Type { .. } | Action::Key(_) => true,
        Action::Click(n) | Action::Double(n) => snap.get(*n).is_some_and(|e| matches!(e.role, Role::Button | Role::Field | Role::Checkbox) && start(&e.name) != start(name)),
        // «Deshacer» o «Pegar» cambian lo que hay adelante. Las que abren algo («Settings…») y las carpetas del Finder sí valen.
        Action::Menu(n) => snap.bundle != "com.apple.finder" && snap.commands.iter().any(|c| c.n == *n && !c.name.ends_with(['…', '.']) && start(&c.name) != start(name)),
        _ => false,
    }
}

/// La app que probablemente haga falta y no está adelante. Es una pista para el modelo, no una orden.
pub fn elsewhere(request: &str, snap: &Snapshot, apps: &dyn Apps, l: &Locale) -> Option<String> {
    let r = normalize(request);
    let r = r.trim_end_matches(['.', '!', '?']);
    let is = |key: &str| l.fast.list(key).iter().any(|p| p.is_match(r));
    for (key, bundle) in [("settings", "com.apple.systempreferences"), ("reminders", "com.apple.reminders")] {
        if is(key) {
            return apps.exact_app(key).filter(|a| a.bundle.eq_ignore_ascii_case(bundle) && !snap.bundle.eq_ignore_ascii_case(bundle)).map(|a| a.name);
        }
    }
    let words: Vec<&str> = r.split(|c: char| !c.is_alphanumeric() && c != '-').collect();
    ["music", "notes", "mail", "calendar", "photos", "maps"].into_iter().find_map(|t| {
        let (_, about) = l.mind.topics.get(t)?;
        if !about.iter().any(|w| words.contains(&w.as_str())) || is_for(t, snap) {
            return None;
        }
        apps.apps_for(t).into_iter().next().map(|a| a.name)
    })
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
    use crate::types::{Command, Rect};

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

    /// Una Mac con lo que trae y una lista de apps de música.
    struct Full(&'static [&'static str]);
    impl Apps for Full {
        fn find_app(&self, name: &str) -> Option<AppRef> {
            let all = [
                ("Music", "com.apple.Music", &["music", "musica", "apple music"][..]),
                ("Spotify", "com.spotify.client", &["spotify"]),
                ("Notes", "com.apple.Notes", &["notes", "notas"]),
                ("System Settings", "com.apple.systempreferences", &["settings", "ajustes"]),
                ("Photos", "com.apple.Photos", &["fotos"]),
            ];
            all.iter().find(|a| a.2.contains(&name)).map(|a| AppRef { name: a.0.into(), bundle: a.1.into(), path: String::new() })
        }
        fn apps_for(&self, topic: &str) -> Vec<AppRef> {
            match topic {
                "music" => self.0.iter().filter_map(|n| self.find_app(n)).collect(),
                "notes" | "photos" => self.find_app(if topic == "notes" { "notas" } else { "fotos" }).into_iter().collect(),
                _ => vec![],
            }
        }
    }
    fn front(bundle: &str, url: Option<&str>, names: &[&str]) -> Snapshot {
        let el =
            |(i, n): (usize, &&str)| Element { n: i as u32 + 1, at: 0, role: Role::Field, name: n.to_string(), value: None, rect: Rect::default(), selected: false, focused: false, disabled: false };
        Snapshot { bundle: bundle.into(), url: url.map(String::from), elements: names.iter().enumerate().map(el).collect(), ..Default::default() }
    }

    #[test]
    fn abre_la_app_antes_de_mirar_la_ventana() {
        let duet = front("com.claude.duet", None, &["Search", "Música para el video"]);
        let mac = Full(&["music"]);
        let go = |t: &str, s: &Snapshot, m: &Full| parse(t, Some(s), m, "es").map(|q| (q.steps, q.rest, q.which));
        let play = |t: &str| Some((open("Music"), Some(t.to_string()), vec![]));
        for t in ["poné música", "Reproducí música", "quiero escuchar música", "play some music", "poné música en Apple Music"] {
            assert_eq!(go(t, &duet, &mac), play(t), "{t}");
        }
        for t in ["Apple Music", "usá Apple Music", "mostrame Apple Music", "abrí Apple Music"] {
            assert_eq!(go(t, &duet, &mac), Some((open("Music"), None, vec![])), "{t}");
        }
        // Sin la pantalla no se sabe si habla de algo que está a la vista.
        assert!(parse("Apple Music", None, &mac, "es").is_none());
        // Ya está en una app o en una página de música, o la pantalla tiene algo que se llama así.
        assert_eq!(go("poné música", &front("com.apple.Music", None, &["Play"]), &mac), None);
        assert_eq!(go("poné música", &front("com.apple.Safari", Some("https://www.youtube.com/watch"), &["Play"]), &mac), None);
        assert_eq!(go("Apple Music", &front("com.claude.duet", None, &["Apple Music"]), &mac), None);
        // Dudoso: lo decide el modelo.
        for t in ["mostrame las notas", "poné la música del video", "poné un ejemplo", "quiero notas"] {
            assert_eq!(go(t, &duet, &mac), None, "{t}");
        }
        // Hay dos y no se sabe cuál usa: pregunta.
        assert_eq!(go("poné música", &duet, &Full(&["music", "spotify"])), Some((vec![], None, vec!["Music".into(), "Spotify".into()])));
        assert_eq!(go("poné música en Spotify", &duet, &Full(&["music", "spotify"])).unwrap().0, open("Spotify"));
    }

    #[test]
    fn pista_solo_si_hace_falta_otra_app() {
        let duet = front("com.claude.duet", None, &["Search"]);
        let hint = |t: &str, s: &Snapshot| elsewhere(t, s, &Full(&["music"]), detect(t, "es"));
        assert_eq!(hint("Haceme una nota que diga pagar la luz", &duet).as_deref(), Some("Notes"));
        assert_eq!(hint("Activá el modo oscuro", &duet).as_deref(), Some("System Settings"));
        assert_eq!(hint("Quiero ver mis fotos", &duet).as_deref(), Some("Photos"));
        assert_eq!(hint("Haceme una nota que diga pagar la luz", &front("com.apple.Notes", None, &[])), None);
        for t in ["Abrí el canal Ventas", "Compartí este canal", "Borrá el archivo lista.txt", "Fill in the name with Ana Torres"] {
            assert_eq!(hint(t, &duet), None, "{t}");
        }
    }

    #[test]
    fn nota_que_una_app_no_esta() {
        let s = front("com.claude.duet", None, &["Search", "Ventas"]);
        let miss = |t: &str| missing(t, &s, &Full(&["music"]), detect(t, "es"));
        assert_eq!(miss("Abrí Zyxwvu").as_deref(), Some("Zyxwvu"));
        for t in ["Abrí Spotify", "Abrí Ventas", "abrí una pestaña", "Abrí el último mail", "Abrí la carpeta Facturas", "Poné música"] {
            assert_eq!(miss(t), None, "{t}");
        }
        let typed = Action::Type { text: "Zyxwvu".into(), into: Some(1), enter: true, over: false };
        assert!(astray("Zyxwvu", &typed, &s) && astray("Zyxwvu", &Action::Click(1), &s) && !astray("Searches", &Action::Click(1), &s));
        assert!(!astray("Gmail", &Action::Url("https://gmail.com".into()), &s));
        let mut s = s;
        s.commands = [(1, "Undo"), (2, "Settings…"), (3, "Downloads")].map(|(n, x)| Command { n, name: x.into() }).to_vec();
        assert!(astray("Zyxwvu", &Action::Menu(1), &s) && !astray("Preferencias", &Action::Menu(2), &s));
        s.bundle = "com.apple.finder".into();
        assert!(!astray("Descargas", &Action::Menu(3), &s));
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
