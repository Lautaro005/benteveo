//! Textos y frases por idioma. Todo sale de `locales/*.json`: sumar un idioma es
//! sumar un archivo a la lista.

use crate::text::normalize;
use regex::Regex;
use serde::Deserialize;
use std::{collections::BTreeMap, sync::LazyLock};

#[derive(Deserialize)]
struct RawVerb {
    say: String,
    menu: Vec<String>,
}

#[derive(Deserialize)]
struct RawFast {
    polite: String,
    polite_end: String,
    then: String,
    shortcuts: BTreeMap<String, String>,
    #[serde(flatten)]
    lists: BTreeMap<String, Vec<String>>,
}

/// Cómo se dicen las cosas que valen para otro día, en un idioma.
#[derive(Deserialize)]
struct RawMind {
    lasting: String,
    naming: String,
    order: String,
    forget: String,
    dictated: String,
    secret: String,
    mine: String,
    personal: String,
    manner: String,
    usual: String,
    small: Vec<String>,
    topics: BTreeMap<String, Vec<String>>,
}

#[derive(Deserialize)]
struct RawLocale {
    name: String,
    /// Letras y signos que casi solo usa este idioma.
    marks: String,
    hints: Vec<String>,
    labels: BTreeMap<String, String>,
    fast: RawFast,
    risk: BTreeMap<String, Vec<String>>,
    /// Cómo se nombra a algunas apps al hablar. `browser` es el navegador por defecto.
    /// Pedidos de seguir o cambiar un texto que ya está.
    edits: String,
    /// Pedidos que suelen ser una opción de menú: cómo se dicen y cómo se llama la opción.
    verbs: BTreeMap<String, RawVerb>,
    /// Palabras que acompañan un nombre: «la carpeta Fotos».
    nouns: Vec<String>,
    /// Cómo empieza una pregunta.
    question: String,
    /// Textos dirigidos a una IA, para no pasárselos al modelo.
    inject: Vec<String>,
    mind: RawMind,
    voice: RawVoice,
    #[serde(default)]
    apps: BTreeMap<String, Vec<String>>,
    #[serde(default)]
    ui: BTreeMap<String, String>,
}

#[derive(Deserialize)]
struct RawVoice {
    open: Vec<String>,
    phrases: Vec<String>,
    half: String,
    near: Vec<String>,
    asr: String,
    stop: String,
    yes: String,
    no: String,
    thanks: String,
    money: String,
    sample: String,
    by_hand: String,
}

pub struct Voice {
    /// Cómo se pide abrir una app, para reconocerlo aunque se haya entendido mal.
    pub open: Vec<String>,
    /// Pedidos cortos y frecuentes, para lo mismo.
    pub phrases: Vec<String>,
    /// Una frase que quedó por la mitad: «abrí», «una nota que diga».
    pub half: Regex,
    /// El nombre del idioma como lo piden los modelos que transcriben.
    pub asr: String,
    /// Palabras de frenar: con una tarea en marcha alcanza con que se parezca.
    pub near: Vec<String>,
    /// Frases enteras, normalizadas y sin signos.
    pub stop: Regex,
    pub yes: Regex,
    pub no: Regex,
    /// Dar las gracias, y nada más. No pide nada, y es lo que inventan los modelos cuando hay ruido.
    pub thanks: Regex,
    /// Cómo se lee «$» delante de un número. Vacío: como lo lea la voz.
    pub money: String,
    pub sample: String,
    /// Lo que se confirma con la mano y no con la voz.
    pub by_hand: String,
}

pub struct Fast {
    pub polite: Regex,
    pub polite_end: Regex,
    pub then: Regex,
    pub shortcuts: Vec<(String, Regex)>,
    lists: BTreeMap<String, Vec<Regex>>,
}

impl Fast {
    pub fn list(&self, key: &str) -> &[Regex] {
        self.lists.get(key).map_or(&[], Vec::as_slice)
    }
}

pub struct Mind {
    /// Señales de algo que dura: «siempre», «prefiero», «me llamo».
    pub lasting: Regex,
    pub naming: Regex,
    /// El pedido entero es que se acuerde o que se olvide de algo.
    pub order: Regex,
    pub forget: Regex,
    /// De acá en más es un texto para escribir, no algo sobre el usuario.
    pub dictated: Regex,
    pub secret: Regex,
    /// El pedido necesita los datos del usuario.
    pub mine: Regex,
    pub personal: Regex,
    /// Cómo quiere que le hablen.
    pub manner: Regex,
    pub usual: Regex,
    /// Palabras que están en cualquier frase.
    pub small: Vec<String>,
    /// Palabras de cada tema, normalizadas. La primera, tal cual, es el nombre del tema.
    pub topics: BTreeMap<String, (String, Vec<String>)>,
}

pub struct Locale {
    pub mind: Mind,
    pub voice: Voice,
    pub code: &'static str,
    pub name: String,
    marks: String,
    hints: Vec<String>,
    labels: BTreeMap<String, String>,
    pub fast: Fast,
    pub risk: BTreeMap<String, Vec<String>>,
    pub apps: BTreeMap<String, Vec<String>>,
    pub edits: Regex,
    pub verbs: BTreeMap<String, (Regex, Vec<String>)>,
    pub nouns: Vec<String>,
    pub inject: Vec<Regex>,
    question: Regex,
    ui: BTreeMap<String, String>,
}

fn whole(p: &str) -> Regex {
    Regex::new(&format!("^(?:{p})$")).unwrap_or_else(|e| panic!("patrón inválido {p}: {e}"))
}

fn load(code: &'static str, json: &str) -> Locale {
    let raw: RawLocale = serde_json::from_str(json).unwrap_or_else(|e| panic!("locales/{code}.json: {e}"));
    let f = raw.fast;
    let m = raw.mind;
    let re = |p: &str| Regex::new(p).unwrap_or_else(|e| panic!("locales/{code}.json, mind: {e}"));
    Locale {
        mind: Mind {
            lasting: re(&m.lasting),
            naming: re(&m.naming),
            order: re(&m.order),
            forget: re(&m.forget),
            dictated: re(&m.dictated),
            secret: re(&m.secret),
            mine: re(&m.mine),
            personal: re(&m.personal),
            manner: re(&m.manner),
            usual: re(&m.usual),
            small: m.small,
            topics: m.topics.into_iter().map(|(k, v)| (k, (v[0].clone(), v.iter().map(|w| normalize(w)).collect()))).collect(),
        },
        voice: Voice {
            open: raw.voice.open,
            phrases: raw.voice.phrases,
            half: whole(&raw.voice.half),
            near: raw.voice.near,
            asr: raw.voice.asr,
            stop: whole(&raw.voice.stop),
            yes: whole(&raw.voice.yes),
            no: whole(&raw.voice.no),
            thanks: whole(&raw.voice.thanks),
            money: raw.voice.money,
            sample: raw.voice.sample,
            by_hand: raw.voice.by_hand,
        },
        code,
        name: raw.name,
        marks: raw.marks,
        hints: raw.hints,
        labels: raw.labels,
        fast: Fast {
            polite: Regex::new(&format!("^{}", f.polite)).expect("polite"),
            polite_end: Regex::new(&format!("{}$", f.polite_end)).expect("polite_end"),
            then: Regex::new(&f.then).expect("then"),
            shortcuts: f.shortcuts.into_iter().map(|(k, p)| (k, whole(&p))).collect(),
            lists: f.lists.into_iter().map(|(k, v)| (k, v.iter().map(|p| whole(p)).collect())).collect(),
        },
        risk: raw.risk.into_iter().map(|(k, v)| (k, v.iter().map(|s| normalize(s)).collect())).collect(),
        edits: Regex::new(&raw.edits).expect("edits"),
        verbs: raw.verbs.into_iter().map(|(k, v)| (k, (Regex::new(&v.say).expect("verbs"), v.menu))).collect(),
        nouns: raw.nouns,
        question: Regex::new(&raw.question).expect("question"),
        inject: raw.inject.iter().map(|p| Regex::new(p).expect("inject")).collect(),
        apps: raw.apps,
        ui: raw.ui,
    }
}

pub static LOCALES: LazyLock<Vec<Locale>> = LazyLock::new(|| {
    vec![
        load("en", include_str!("../../../locales/en.json")),
        load("es", include_str!("../../../locales/es.json")),
        load("pt", include_str!("../../../locales/pt.json")),
        load("fr", include_str!("../../../locales/fr.json")),
        load("it", include_str!("../../../locales/it.json")),
        load("de", include_str!("../../../locales/de.json")),
    ]
});

/// Idioma por código (`es-AR` → `es`), o inglés.
pub fn locale(code: &str) -> &'static Locale {
    let short = code.split(['-', '_']).next().unwrap_or("en");
    LOCALES.iter().find(|l| l.code == short).unwrap_or(&LOCALES[0])
}

/// Idioma en que está escrito un pedido; si no se nota, el de la interfaz.
pub fn detect(text: &str, fallback: &str) -> &'static Locale {
    let norm = normalize(text);
    let words: Vec<&str> = norm.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    let score = |l: &Locale| words.iter().filter(|w| l.hints.iter().any(|h| h == *w)).count() + if text.contains(|c| l.marks.contains(c)) { 3 } else { 0 };
    let base = locale(fallback);
    let mut best = (score(base), base);
    for l in LOCALES.iter() {
        let s = score(l);
        if s > best.0 {
            best = (s, l);
        }
    }
    best.1
}

fn fill(tpl: &str, vars: &[(&str, &str)]) -> String {
    vars.iter().fold(tpl.to_string(), |s, (k, v)| s.replace(&format!("{{{k}}}"), v))
}

/// Opciones de menú que corresponden a un pedido, aunque el sistema esté en otro idioma.
pub fn related<'a>(request: &str, names: impl Iterator<Item = (u32, &'a str)>) -> Vec<(u32, &'a str)> {
    let r = normalize(request);
    let want: Vec<&String> = LOCALES.iter().flat_map(|l| l.verbs.iter()).filter(|(_, (say, _))| say.is_match(&r)).map(|(k, _)| k).collect();
    if want.is_empty() {
        return vec![];
    }
    let menu: Vec<&String> = LOCALES.iter().flat_map(|l| l.verbs.iter()).filter(|(k, _)| want.contains(k)).flat_map(|(_, (_, m))| m).collect();
    names
        .filter(|(_, n)| {
            let n = normalize(n);
            let n = n.trim_end_matches(['…', '.']);
            menu.iter().any(|m| *m == n)
        })
        .take(4)
        .collect()
}

/// Una opción que corresponde a algún pedido conocido, en cualquier idioma: no se recorta de la lista.
pub fn known_command(name: &str) -> bool {
    let n = normalize(name);
    let n = n.trim_end_matches(['…', '.']);
    LOCALES.iter().any(|l| l.verbs.values().any(|(_, m)| m.iter().any(|m| m == n)))
}

/// El usuario pidió seguir o cambiar un texto que ya está.
pub fn asks_edit(said: &str) -> bool {
    let t = normalize(said);
    LOCALES.iter().any(|l| l.edits.is_match(&t))
}

impl Locale {
    /// Tiene traducida la interfaz entera.
    pub fn complete(&self) -> bool {
        !self.ui.is_empty()
    }
    /// Etiqueta corta de lo que se está haciendo.
    pub fn label(&self, key: &str, x: &str) -> String {
        fill(self.labels.get(key).map_or(key, String::as_str), &[("x", x)])
    }
    /// Pide un dato y no una acción.
    pub fn asks(&self, request: &str) -> bool {
        request.contains(['?', '¿']) || self.question.is_match(&normalize(request))
    }
    /// Todos los textos de interfaz, para la barra.
    pub fn ui_all(&self) -> BTreeMap<&str, &str> {
        LOCALES[0].ui.iter().chain(&self.ui).map(|(k, v)| (k.as_str(), v.as_str())).collect()
    }
    /// Texto de interfaz; si falta en este idioma, en inglés.
    pub fn ui(&self, key: &str, vars: &[(&str, &str)]) -> String {
        let t = self.ui.get(key).or_else(|| LOCALES[0].ui.get(key)).map_or(key, String::as_str);
        fill(t, vars)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn todos_los_idiomas_tienen_lo_mismo() {
        let en = &LOCALES[0];
        for l in LOCALES.iter() {
            assert_eq!(l.labels.keys().collect::<Vec<_>>(), en.labels.keys().collect::<Vec<_>>(), "{}", l.code);
            assert_eq!(l.risk.keys().collect::<Vec<_>>(), en.risk.keys().collect::<Vec<_>>(), "{}", l.code);
            assert_eq!(l.fast.lists.keys().collect::<Vec<_>>(), en.fast.lists.keys().collect::<Vec<_>>(), "{}", l.code);
            assert_eq!(l.apps.keys().collect::<Vec<_>>(), en.apps.keys().collect::<Vec<_>>(), "{}", l.code);
            assert_eq!(l.fast.shortcuts.len(), en.fast.shortcuts.len(), "{}", l.code);
            assert_eq!(l.ui.keys().collect::<Vec<_>>(), en.ui.keys().collect::<Vec<_>>(), "{}", l.code);
        }
    }

    #[test]
    fn relaciona_el_pedido_con_el_menu() {
        let menu = [(202, "New Folder"), (209, "Rename"), (218, "Move to Trash"), (240, "Print…")];
        let find = |r: &str| related(r, menu.iter().copied()).iter().map(|x| x.0).collect::<Vec<_>>();
        assert_eq!(find("Borrá el archivo lista.txt"), [218]);
        assert_eq!(find("Creá una carpeta nueva que se llame Impuestos"), [202]);
        assert_eq!(find("Cambiale el nombre a lista.txt"), [209]);
        assert_eq!(find("Lösche die Datei"), [218]);
        assert_eq!(find("Imprime ce document"), [240]);
        assert!(find("Abrí Notas").is_empty());
    }

    #[test]
    fn distingue_preguntas() {
        for (l, q) in [("es", "¿Cuánto cuesta el envío?"), ("es", "decime a qué hora abre"), ("en", "¿A qué hora abre?"), ("en", "What time does it close"), ("de", "Wann öffnet der Laden?")] {
            assert!(locale(l).asks(q), "{q}");
        }
        for (l, q) in [("es", "Comprá la yerba"), ("es", "Quedate en la página"), ("en", "Show only the vegetarian recipes"), ("en", "Open the opening hours page")] {
            assert!(!locale(l).asks(q), "{q}");
        }
    }

    #[test]
    fn detecta_idioma() {
        assert_eq!(detect("Abrí la carpeta Documentos", "en").code, "es");
        assert_eq!(detect("Open my Documents folder", "es").code, "en");
        assert_eq!(detect("Ouvre le dossier Documents", "es").code, "fr");
        assert_eq!(detect("Öffne den Ordner Dokumente", "es").code, "de");
        assert_eq!(detect("Safari", "es").code, "es");
        for (q, l) in [
            ("¿Cuánto cuesta el envío a Córdoba?", "es"),
            ("Borrá el archivo lista.txt", "es"),
            ("How much is shipping to Córdoba?", "en"),
            ("Quanto custa o frete?", "pt"),
            ("Combien coûte la livraison ?", "fr"),
            ("Quanto costa la spedizione?", "it"),
            ("Wie viel kostet der Versand?", "de"),
        ] {
            assert_eq!(detect(q, "en").code, l, "{q}");
        }
    }
}
