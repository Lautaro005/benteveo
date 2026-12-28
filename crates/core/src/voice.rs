//! La voz: cuándo empieza y termina una frase, quién la entiende y cómo se lee una respuesta.
//! El audio solo se le manda a un modelo que corre en esta compu, y no se guarda.

use crate::{
    i18n::{LOCALES, Locale},
    models::{Ask, Client, Kind, Model, base64},
    text::normalize,
};
use anyhow::{Result, bail};
use earshot::{Detector, FRAME_SIZE};
use regex::Regex;
use serde_json::json;
use std::{collections::VecDeque, sync::LazyLock, time::Duration};

/// Todo se escucha a 16.000 muestras por segundo, en un canal.
pub const RATE: u32 = 16_000;
const FRAME_MS: usize = FRAME_SIZE * 1000 / RATE as usize;
const fn frames(ms: usize) -> usize {
    ms / FRAME_MS
}
/// Lo de antes de la primera palabra que se guarda, para no perder su comienzo.
const BEFORE: usize = frames(320) * FRAME_SIZE;
/// Un silencio así puede ser el final: ya se va entendiendo lo dicho.
const PAUSE: usize = frames(240);
/// Un silencio así es el final.
const END: usize = frames(640);
/// Menos voz que esto es un golpe o una tos.
const LEAST: usize = frames(130);
const LONGEST: usize = 30 * RATE as usize;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Moment {
    /// Alguien empezó a hablar.
    Began,
    /// Se calló un instante. Va lo dicho hasta acá.
    Paused,
    /// Siguió hablando: lo que se iba entendiendo ya no sirve.
    Resumed,
    /// Terminó la frase.
    Ended,
    /// No era una frase.
    Dropped,
}

/// Separa las frases de un audio continuo.
pub struct Turns {
    detector: Box<Detector>,
    rest: Vec<f32>,
    before: VecDeque<f32>,
    phrase: Vec<f32>,
    /// Los últimos 32 cuadros: un bit por cada uno con voz.
    recent: u32,
    voiced: usize,
    quiet: usize,
    talking: bool,
    /// Mientras Benteveo habla hace falta más voz para creer que lo interrumpen.
    pub strict: bool,
    /// La frase termina cuando lo diga el usuario: un silencio no la corta.
    pub held: bool,
}

impl Default for Turns {
    fn default() -> Self {
        Turns { detector: Detector::default_boxed(), rest: vec![], before: VecDeque::new(), phrase: vec![], recent: 0, voiced: 0, quiet: 0, talking: false, strict: false, held: false }
    }
}

impl Turns {
    pub fn push(&mut self, audio: &[f32], on: &mut impl FnMut(Moment, &[f32])) {
        self.rest.extend_from_slice(audio);
        let whole = self.rest.len() / FRAME_SIZE * FRAME_SIZE;
        let ready: Vec<f32> = self.rest.drain(..whole).collect();
        for f in ready.as_chunks::<FRAME_SIZE>().0 {
            self.frame(f, on);
        }
    }

    fn frame(&mut self, f: &[f32], on: &mut impl FnMut(Moment, &[f32])) {
        let score = self.detector.predict(f).as_f32();
        let voice = score > if self.talking { 0.35 } else { 0.55 };
        self.recent = self.recent << 1 | voice as u32;
        if !self.talking {
            self.before.extend(f);
            let extra = self.before.len().saturating_sub(BEFORE);
            self.before.drain(..extra);
            let (need, of) = if self.strict { (11, 14) } else { (4, 6) };
            if (self.recent & ((1 << of) - 1)).count_ones() >= need {
                self.talking = true;
                self.voiced = need as usize;
                self.quiet = 0;
                self.phrase = self.before.drain(..).collect();
                on(Moment::Began, &self.phrase);
            }
            return;
        }
        self.phrase.extend_from_slice(f);
        if voice {
            // Un cuadro suelto en medio del silencio no es seguir hablando.
            if self.quiet >= PAUSE && (self.recent & 0b111).count_ones() < 2 {
                self.quiet += 1;
            } else {
                if self.quiet >= PAUSE {
                    on(Moment::Resumed, &[]);
                }
                self.quiet = 0;
                self.voiced += 1;
            }
        } else {
            self.quiet += 1;
            if self.quiet == PAUSE && self.voiced >= LEAST {
                on(Moment::Paused, &self.phrase);
            }
        }
        if self.quiet >= END && !self.held || self.phrase.len() >= LONGEST {
            self.close(on);
        }
    }

    fn close(&mut self, on: &mut impl FnMut(Moment, &[f32])) {
        let ok = self.voiced >= LEAST;
        on(if ok { Moment::Ended } else { Moment::Dropped }, &self.phrase);
        self.talking = false;
        self.recent = 0;
        self.phrase.clear();
    }

    /// Terminó porque lo dijo el usuario, no por el silencio.
    pub fn finish(&mut self, on: &mut impl FnMut(Moment, &[f32])) {
        if self.talking {
            self.close(on);
        }
    }
}

/// Qué tan fuerte se oye, de 0 a 1, para mostrarlo.
pub fn level(audio: &[f32]) -> f32 {
    let power = audio.iter().map(|x| x * x).sum::<f32>() / audio.len().max(1) as f32;
    // De -55 a -15 decibeles.
    ((10.0 * power.max(1e-9).log10() + 55.0) / 40.0).clamp(0.0, 1.0)
}

/// Pasa de la frecuencia del micrófono a la que hace falta, sin ruidos de más.
pub struct Resampler {
    /// Un filtro por cada posición posible entre dos muestras.
    filters: Vec<Vec<f32>>,
    step: usize,
    phase: usize,
    at: usize,
    kept: Vec<f32>,
}

impl Resampler {
    pub fn new(from: u32, to: u32) -> Resampler {
        let (mut a, mut b) = (from.max(1), to.max(1));
        while b != 0 {
            (a, b) = (b, a % b);
        }
        let (step, phases) = ((from.max(1) / a) as usize, (to.max(1) / a) as usize);
        let cut = (to as f64 / from.max(1) as f64).min(1.0);
        let half = (12.0 / cut).ceil() as i64;
        let filter = |p: usize| {
            let shift = p as f64 / phases as f64;
            let tap = |i: i64| {
                let x = i as f64 - shift;
                let sinc = if x.abs() < 1e-9 { 1.0 } else { (std::f64::consts::PI * cut * x).sin() / (std::f64::consts::PI * cut * x) };
                cut * sinc * (std::f64::consts::FRAC_PI_2 * x / (half as f64 + 1.0)).cos().powi(2)
            };
            (-half..=half + 1).map(|i| tap(i) as f32).collect()
        };
        Resampler { filters: (0..phases).map(filter).collect(), step, phase: 0, at: 0, kept: vec![0.0; half as usize] }
    }

    pub fn push(&mut self, audio: &[f32]) -> Vec<f32> {
        self.kept.extend_from_slice(audio);
        let mut out = Vec::new();
        while self.at + self.filters[self.phase].len() <= self.kept.len() {
            let f = &self.filters[self.phase];
            out.push(self.kept[self.at..].iter().zip(f).map(|(x, k)| x * k).sum());
            self.phase += self.step;
            self.at += self.phase / self.filters.len();
            self.phase %= self.filters.len();
        }
        let gone = self.at.min(self.kept.len());
        self.kept.drain(..gone);
        self.at -= gone;
        out
    }
}

/// El audio como archivo WAV de 16 bits.
pub fn wav(audio: &[f32], rate: u32) -> Vec<u8> {
    let n = audio.len() as u32 * 2;
    let mut b = Vec::with_capacity(44 + n as usize);
    b.extend(b"RIFF");
    b.extend((36 + n).to_le_bytes());
    b.extend(b"WAVEfmt ");
    b.extend(16u32.to_le_bytes());
    b.extend([1, 0, 1, 0]);
    b.extend(rate.to_le_bytes());
    b.extend((rate * 2).to_le_bytes());
    b.extend([2, 0, 16, 0]);
    b.extend(b"data");
    b.extend(n.to_le_bytes());
    b.extend(audio.iter().flat_map(|x| ((x.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes()));
    b
}

/// Las muestras de un WAV de 16 bits y un canal, con su frecuencia.
pub fn unwav(b: &[u8]) -> Option<(Vec<f32>, u32)> {
    let mut at = 12;
    let mut rate = None;
    // Los bloques vienen en cualquier orden y puede haber otros.
    while b.get(..4)? == b"RIFF" {
        let size = u32::from_le_bytes(b.get(at + 4..at + 8)?.try_into().ok()?) as usize;
        let (name, body) = (&b[at..at + 4], &b[at + 8..]);
        if name == b"fmt " {
            if body.get(2..4)? != [1, 0] || body.get(14..16)? != [16, 0] {
                return None;
            }
            rate = Some(u32::from_le_bytes(body.get(4..8)?.try_into().ok()?));
        } else if name == b"data" {
            let audio = &body[..size.min(body.len())];
            return Some((audio.as_chunks::<2>().0.iter().map(|c| i16::from_le_bytes([c[0], c[1]]) as f32 / 32768.0).collect(), rate?));
        }
        at += 8 + size + size % 2;
    }
    None
}

/// Lo que dijo, sin lo que agregan los modelos. `None` si no hay palabras.
pub fn clean(text: &str) -> Option<String> {
    static NOISE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"<\|?[^<>]*\|?>|\[[^\[\]]*\]|\([^()]*\)|[♪♫]").expect("ruido"));
    let t = NOISE.replace_all(text, " ");
    let t = t.split_whitespace().collect::<Vec<_>>().join(" ");
    let t = t.trim_matches(['"', '“', '”', '«', '»', ' ']);
    // El punto lo pone el modelo: «lista.txt.» no se llama así.
    let t = if t.ends_with("...") { t.trim_end_matches('.') } else { t.strip_suffix('.').unwrap_or(t) };
    t.chars().any(char::is_alphanumeric).then(|| t.to_string())
}

/// Lo que se dice con una sola palabra y no es un pedido para el modelo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Order {
    Stop,
    Yes,
    No,
}

fn words(text: &str) -> String {
    let t: String = normalize(text).chars().map(|c| if ",.!¡¿?;:".contains(c) { ' ' } else { c }).collect();
    t.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Solo da las gracias. Con ruido de fondo, los modelos que escuchan suelen inventar justo eso.
pub fn thanks(text: &str) -> bool {
    let t = words(text);
    LOCALES.iter().any(|l| l.voice.thanks.is_match(&t))
}

pub fn order(text: &str) -> Option<Order> {
    let t = words(text);
    LOCALES.iter().find_map(|l| {
        let v = &l.voice;
        [(&v.stop, Order::Stop), (&v.no, Order::No), (&v.yes, Order::Yes)].into_iter().find(|x| x.0.is_match(&t)).map(|x| x.1)
    })
}

/// Lo mismo con una tarea en marcha: una sola palabra que se parece a una de frenar también frena.
/// Frenar de más se arregla repitiendo; no frenar, no.
pub fn order_now(text: &str) -> Option<Order> {
    order(text).or_else(|| {
        let t = normalize(text);
        let near = |w: &String| apart(&t, w) <= if w.len() > 4 { 2 } else { 1 };
        (t.len() > 3 && t.chars().all(char::is_alphabetic) && LOCALES.iter().flat_map(|l| &l.voice.near).any(near)).then_some(Order::Stop)
    })
}

/// La frase quedó por la mitad: falta qué abrir, qué buscar o qué escribir.
pub fn half(text: &str, l: &Locale) -> bool {
    let t = words(text);
    !text.trim_end().ends_with('?') && order(text).is_none() && l.voice.half.is_match(&t)
}

/// Cómo suena, a grandes rasgos: «Abris Potify» y «Abrí Spotify» suenan igual.
fn sound(text: &str) -> String {
    let mut t: String = words(text).chars().filter(|c| c.is_alphanumeric()).collect();
    for (a, b) in [
        ("ph", "f"),
        ("ch", "k"),
        ("qu", "k"),
        ("ce", "se"),
        ("ci", "si"),
        ("ge", "je"),
        ("gi", "ji"),
        ("ou", "o"),
        ("au", "o"),
        ("ll", "i"),
        ("h", ""),
        ("c", "k"),
        ("v", "b"),
        ("z", "s"),
        ("y", "i"),
        ("x", "ks"),
    ] {
        t = t.replace(a, b);
    }
    let mut out = String::new();
    for c in t.chars() {
        if !out.ends_with(c) {
            out.push(c);
        }
    }
    // «Claude» y «Store» no se dicen con la última.
    if out.len() > 4 && out.ends_with('e') {
        out.pop();
    }
    out
}

/// Lo que quiso decir, cuando lo que se entendió suena casi igual a pedir una app instalada. `apps` son
/// nombre dicho y nombre de la app. Va después de transcribir: escrito junto al audio, el modelo lo
/// repetiría. Con dos apps igual de parecidas no elige.
pub fn mend(text: &str, apps: &[(String, String)], l: &Locale) -> Option<String> {
    let said = words(text);
    if said.is_empty() || said.split(' ').count() > 5 || said.chars().any(|c| c.is_ascii_digit()) || text.contains('?') {
        return None;
    }
    // Ya se entendió bien.
    if l.fast.list("open").iter().filter_map(|r| r.captures(&said)).any(|c| apps.iter().any(|(n, _)| *n == c["app"])) {
        return None;
    }
    let heard: Vec<char> = sound(text).chars().collect();
    if let Some(p) = l.voice.phrases.iter().find(|p| apart(&sound(p), &heard.iter().collect::<String>()) == 1) {
        return Some(p.clone());
    }
    // Cada error en el nombre se paga: uno corto tiene que sonar exacto.
    let mut best: Vec<(usize, &str, &str)> = vec![];
    for verb in &l.voice.open {
        let v = sound(verb);
        let start: String = v.chars().take(3).collect();
        for cut in 3..heard.len().min(v.chars().count() + 4) {
            let (head, tail): (String, String) = (heard[..cut].iter().collect(), heard[cut..].iter().collect());
            let off = apart(&head, &v);
            if !head.starts_with(&start) || off > 2 {
                continue;
            }
            for (name, app) in apps {
                let n = sound(name);
                let size = n.chars().count();
                let d = apart(&tail, &n);
                if size > 3 && d <= size / 6 {
                    best.push((d * 3 + off, verb, app));
                }
            }
        }
    }
    let (least, verb, app) = *best.iter().min()?;
    if best.iter().any(|b| b.0 == least && b.2 != app) {
        return None;
    }
    Some(format!("{verb} {app}"))
}

/// Cuántas letras hay que cambiar para ir de una palabra a la otra.
pub fn apart(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.chars().enumerate() {
        let mut left = i + 1;
        for (j, y) in b.iter().enumerate() {
            let now = (row[j] + (x != *y) as usize).min(row[j + 1] + 1).min(left + 1);
            row[j] = left;
            left = now;
        }
        row[b.len()] = left;
    }
    row[b.len()]
}

/// Una respuesta en pedazos para leer en voz alta: sin direcciones, marcas ni puntos de miles.
pub fn speakable(text: &str, l: &Locale) -> Vec<String> {
    static LINK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"https?://(?:www\.)?([^\s/?#]+)[^\s]*").expect("enlace"));
    static MARKS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[*_`#>|«»“”\x22]+|^\s*[-•·]\s+").expect("marcas"));
    static DOTS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b\d{1,3}(?:[.\u{a0}\u{202f}]\d{3})+\b").expect("miles"));
    static COMMAS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b\d{1,3}(?:,\d{3})+\b").expect("miles"));
    static MONEY: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\$\s?(\d+(?:[.,]\d{1,2})?)").expect("precio"));
    let mut out: Vec<String> = vec![];
    let mut size = 0;
    for line in text.lines() {
        let t = LINK.replace_all(line, "$1");
        let t = MARKS.replace_all(&t, " ");
        let digits = |c: &regex::Captures| c[0].chars().filter(char::is_ascii_digit).collect::<String>();
        let t = if l.code == "en" { COMMAS.replace_all(&t, digits) } else { DOTS.replace_all(&t, digits) };
        let t = if l.voice.money.is_empty() { t } else { MONEY.replace_all(&t, format!("$1 {}", l.voice.money).as_str()).into_owned().into() };
        let t: String = t.chars().filter(|c| c.is_alphanumeric() || c.is_whitespace() || c.is_ascii_punctuation() || "¿¡°€£…’".contains(*c)).collect();
        for s in sentences(&t) {
            // Una respuesta larga se lee en la pantalla: en voz alta va el comienzo.
            if size > 420 {
                return out;
            }
            size += s.chars().count();
            match out.last_mut() {
                Some(o) if o.chars().count() + s.chars().count() < 90 => {
                    o.push(' ');
                    o.push_str(&s);
                }
                _ => out.push(s),
            }
        }
    }
    out
}

fn sentences(t: &str) -> Vec<String> {
    let c: Vec<char> = t.chars().collect();
    let mut out = vec![];
    let mut now = String::new();
    for (i, ch) in c.iter().enumerate() {
        now.push(*ch);
        let next = c.get(i + 1).is_none_or(|n| n.is_whitespace());
        let long = now.chars().count() > 180;
        if next && (".!?…:;".contains(*ch) || long && *ch == ',' || long && now.chars().count() > 260) {
            out.push(std::mem::take(&mut now));
        }
    }
    out.push(now);
    out.into_iter().map(|s| s.split_whitespace().collect::<Vec<_>>().join(" ")).filter(|s| s.chars().any(char::is_alphanumeric)).collect()
}

/// Un pedido local tarda décimas; cargar el modelo, algunos segundos.
const WAIT: Duration = Duration::from_secs(40);

impl Client {
    /// Lo que dice un audio, en alguno de estos idiomas. Solo con un modelo de esta compu.
    pub async fn hear(&self, m: &Model, audio: &[f32], langs: &[&Locale]) -> Result<String> {
        if !m.server.on_this_mac() {
            bail!("el audio no sale de esta compu");
        }
        let names: Vec<&str> = langs.iter().map(|l| l.voice.asr.as_str()).collect();
        // Nada escrito junto al audio: el modelo lo repetiría como si lo hubieran dicho.
        let ask = Ask { system: format!("Perform ASR in {}.", names.join(" or ")), audio_wav: Some(wav(audio, RATE)), max_tokens: 200, ..Default::default() };
        Ok(self.ask(m, &ask, |_| ()).await?.0)
    }

    /// Las voces propias de un modelo. Vacío si su servidor no lo hace hablar.
    pub async fn voices(&self, m: &Model) -> Vec<String> {
        if m.server.kind != Kind::Llama && m.server.kind != Kind::Custom || !m.server.on_this_mac() {
            return vec![];
        }
        let path = format!("/props?model={}", crate::models::url_part(&m.id));
        let v = self.get(&m.server, &path, WAIT).await.unwrap_or_default();
        v["voices"].as_array().map_or(vec![], |a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect())
    }

    /// Lee un texto con la voz del modelo. `on` recibe el audio a medida que sale, con su frecuencia.
    pub async fn say(&self, m: &Model, voice: &str, text: &str, mut on: impl FnMut(&[f32], u32) + Send) -> Result<()> {
        let body = json!({"model": m.id, "input": text, "voice": voice, "stream": true, "response_format": "pcm"});
        let mut r = self.auth(self.http.post(format!("{}/tts", m.server.base)).json(&body), &m.server).timeout(WAIT).send().await?;
        if !r.status().is_success() {
            bail!("{}: {}", r.status().as_u16(), crate::text::clip(&r.text().await.unwrap_or_default(), 140));
        }
        let kind = r.headers().get("content-type").and_then(|x| x.to_str().ok()).unwrap_or("").to_string();
        let part = |k: &str| kind.split(';').find_map(|p| p.trim().strip_prefix(k)).map(str::to_string);
        let rate = part("rate=").and_then(|x| x.parse().ok()).unwrap_or(24_000);
        let float = part("encoding=").is_none_or(|e| e == "float");
        let wide = if float { 4 } else { 2 };
        let mut left: Vec<u8> = vec![];
        while let Some(c) = r.chunk().await? {
            left.extend_from_slice(&c);
            let whole = left.len() / wide * wide;
            let audio: Vec<f32> = if float {
                left[..whole].as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect()
            } else {
                left[..whole].as_chunks::<2>().0.iter().map(|b| i16::from_le_bytes([b[0], b[1]]) as f32 / 32768.0).collect()
            };
            left.drain(..whole);
            if !audio.is_empty() {
                on(&audio, rate);
            }
        }
        Ok(())
    }

    /// Respuesta con audio en la propia conversación, como la da la API de OpenAI.
    pub(crate) async fn chat_speaks(&self, m: &Model) -> bool {
        let body = json!({"model":m.id,"max_tokens":120,"modalities":["text","audio"],"audio":{"format":"wav","voice":"alloy"},"messages":[{"role":"user","content":"Say hello."}]});
        self.raw(&m.server, &body).await.is_ok_and(|v| v["choices"][0]["message"]["audio"]["data"].as_str().is_some_and(|d| d.len() > base64(&[0; 1500]).len()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::locale;

    #[test]
    fn corrige_la_app_que_se_entendio_mal() {
        let apps: Vec<(String, String)> = [
            ("music", "Music"),
            ("apple music", "Music"),
            ("spotify", "Spotify"),
            ("claude", "Claude"),
            ("app store", "App Store"),
            ("maps", "Maps"),
            ("fotos", "Photos"),
            ("notas", "Notes"),
            ("google chrome", "Google Chrome"),
        ]
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .into();
        let es = crate::i18n::locale("es");
        for (heard, want) in [
            ("Habría Apple Music", "Abrí Music"),
            ("Abris Potify", "Abrí Spotify"),
            ("Abriclod", "Abrí Claude"),
            ("Habría pastor", "Abrí App Store"),
            ("Abrig Google Chrome", "Abrí Google Chrome"),
            ("Pone mosica", "Poné música"),
        ] {
            assert_eq!(mend(heard, &apps, es).as_deref(), Some(want), "{heard}");
        }
        // Lo que ya está bien, lo que es otra cosa y lo que apenas se parece quedan como están.
        for t in [
            "Abrí Spotify",
            "Abrí la foto",
            "Abrí más",
            "Abrí la nota",
            "Habría que ver las fotos del viaje",
            "Abrí la carpeta Facturas",
            "Abrí Fotos 2",
            "¿Habría música?",
            "Compará los precios",
            "Gracias",
        ] {
            assert_eq!(mend(t, &apps, es), None, "{t}");
        }
    }

    #[test]
    fn espera_una_frase_que_quedo_por_la_mitad() {
        let es = crate::i18n::locale("es");
        for t in ["Abrí", "Habría", "Creá una nota que diga", "Abrí Notas y", "Buscá"] {
            assert!(half(t, es), "{t}");
        }
        for t in ["Apple Music", "Poné música", "No", "Mejor no", "Abrí Notas", "¿De qué trata y por qué?", "Frená"] {
            assert!(!half(t, es), "{t}");
        }
    }

    #[test]
    fn gracias_no_es_un_pedido() {
        for t in ["Gracias", "¡Muchas gracias!", "Thank you.", "Thanks for watching!", "Obrigado", "Merci.", "Grazie mille", "Vielen Dank"] {
            assert!(thanks(t), "{t}");
        }
        for t in ["Escribí gracias", "gracias, ahora abrí Notas", "thank you card", "Danke, öffne Safari"] {
            assert!(!thanks(t), "{t}");
        }
    }

    #[test]
    fn ordenes_de_una_palabra() {
        for (t, o) in [
            ("Frenar.", Order::Stop),
            ("¡Pará!", Order::Stop),
            ("Stop.", Order::Stop),
            ("Cancela.", Order::Stop),
            ("Arrête.", Order::Stop),
            ("Sí, dale.", Order::Yes),
            ("Yes.", Order::Yes),
            ("No.", Order::No),
            ("No, no", Order::No),
        ] {
            assert_eq!(order(t), Some(o), "{t}");
        }
        for t in ["Pará el video de YouTube", "No, que diga el jueves a las 10", "Sí, pero con guiones", "Stop the music", "Abrir la carpeta Facturas"] {
            assert_eq!(order(t), None, "{t}");
        }
    }

    #[test]
    fn con_una_tarea_en_marcha_frena_aunque_se_entienda_mal() {
        assert_eq!((apart("frena", "frena"), apart("prena", "frena"), apart("flina", "frena"), apart("", "para")), (0, 1, 2, 4));
        for t in ["Prena.", "Flina.", "Frenna", "Hara.", "Stopp", "Cancella.", "Frená"] {
            assert_eq!(order_now(t), Some(Order::Stop), "{t}");
        }
        for t in ["Rojo", "Mañana", "Impuestos", "Más grande", "Dos", "Prena la luz"] {
            assert_eq!(order_now(t), None, "{t}");
        }
        assert_eq!((order_now("No."), order_now("Sí")), (Some(Order::No), Some(Order::Yes)));
    }

    #[test]
    fn limpia_lo_que_agrega_el_modelo() {
        assert_eq!(clean(" «Abrí la carpeta Facturas.» ").as_deref(), Some("Abrí la carpeta Facturas"));
        assert_eq!(clean("Mandá a la papelera apuntes.txt.").as_deref(), Some("Mandá a la papelera apuntes.txt"));
        assert_eq!(clean("¿Cuánto cuesta?").as_deref(), Some("¿Cuánto cuesta?"));
        for t in ["", " . ", "[música]", "<|nospeech|>", "(risas)", "♪♪"] {
            assert_eq!(clean(t), None, "{t}");
        }
    }

    #[test]
    fn lee_sin_marcas_ni_puntos_de_miles() {
        let es = locale("es");
        assert_eq!(speakable("El envío a Córdoba cuesta $4.500 y tarda 3 días.", es), ["El envío a Córdoba cuesta 4500 pesos y tarda 3 días."]);
        assert_eq!(speakable("Cuesta 1.250.000. Pesa 2.5 kg.", es), ["Cuesta 1250000. Pesa 2.5 kg."]);
        assert_eq!(speakable("It costs $1,250.50", locale("en")), ["It costs $1250.50"]);
        assert_eq!(speakable("- **Pan**\n- Leche\nMirá https://www.almacen.example/pan?x=1 😀", es), ["Pan Leche Mirá almacen.example"]);
        assert!(speakable("**", es).is_empty());
        let long = speakable(&"Esta es una frase de prueba bastante común. ".repeat(40), es);
        let total: usize = long.iter().map(|s| s.chars().count()).sum();
        assert!((380..560).contains(&total) && long.iter().all(|s| s.ends_with('.') && s.chars().count() <= 100), "{total}");
        assert!(speakable(&"palabra ".repeat(100), es).iter().all(|s| s.chars().count() < 280));
    }

    #[test]
    fn el_wav_va_y_vuelve() {
        let a: Vec<f32> = (0..1000).map(|i| (i as f32 / 20.0).sin() * 0.5).collect();
        let (b, rate) = unwav(&wav(&a, RATE)).unwrap();
        assert_eq!((b.len(), rate), (1000, RATE));
        assert!(a.iter().zip(&b).all(|(x, y)| (x - y).abs() < 1e-3));
        assert_eq!(unwav(b"RIFF"), None);
    }

    #[test]
    fn cambia_la_frecuencia_sin_ensuciar() {
        for from in [48_000u32, 44_100, 24_000, 16_000, 8_000] {
            let tone = |hz: f32| -> Vec<f32> { (0..from).map(|i| (i as f32 * hz * std::f32::consts::TAU / from as f32).sin()).collect() };
            let run = |x: Vec<f32>| {
                let mut r = Resampler::new(from, RATE);
                // En pedazos de cualquier tamaño, como llegan del micrófono.
                let y: Vec<f32> = x.chunks(777).flat_map(|c| r.push(c)).collect();
                let mid = &y[2000..y.len() - 2000];
                (y.len(), (mid.iter().map(|v| v * v).sum::<f32>() / mid.len() as f32).sqrt())
            };
            let (n, power) = run(tone(440.0));
            assert!(n.abs_diff(RATE as usize) < 60, "{from}: {n}");
            assert!((power - 0.707).abs() < 0.02, "{from}: {power}");
            // Lo que no entra en 16.000 desaparece en vez de volverse otro tono.
            if from > 40_000 {
                assert!(run(tone(12_000.0)).1 < 0.02, "{from}");
            }
        }
    }

    fn moments(audio: &[f32], strict: bool) -> Vec<Moment> {
        let mut t = Turns { strict, ..Default::default() };
        let mut out = vec![];
        audio.chunks(700).for_each(|c| t.push(c, &mut |m, _| out.push(m)));
        out
    }

    #[test]
    fn el_silencio_y_el_ruido_no_son_una_frase() {
        assert!(moments(&vec![0.0; 32_000], false).is_empty());
        let mut seed = 7u32;
        let noise: Vec<f32> = (0..48_000)
            .map(|_| {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (seed as f32 / u32::MAX as f32 - 0.5) * 0.05
            })
            .collect();
        assert!(!moments(&noise, false).contains(&Moment::Ended));
        let hum: Vec<f32> = (0..48_000).map(|i| (i as f32 * 0.02).sin() * 0.2).collect();
        assert!(!moments(&hum, true).contains(&Moment::Ended));
    }
}
