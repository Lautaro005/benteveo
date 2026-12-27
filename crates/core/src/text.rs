//! Normalización de texto que conserva a qué parte del original corresponde cada letra.

fn fold(c: char) -> Option<&'static str> {
    Some(match c {
        'á' | 'à' | 'â' | 'ä' | 'ã' | 'å' => "a",
        'é' | 'è' | 'ê' | 'ë' => "e",
        'í' | 'ì' | 'î' | 'ï' => "i",
        'ó' | 'ò' | 'ô' | 'ö' | 'õ' => "o",
        'ú' | 'ù' | 'û' | 'ü' => "u",
        'ñ' => "n",
        'ç' => "c",
        'ß' => "ss",
        'œ' => "oe",
        'æ' => "ae",
        '’' | '‘' | '`' | '´' => "'",
        '“' | '”' | '«' | '»' => "\"",
        '¿' | '¡' => "",
        '\u{a0}' | '\u{202f}' | '\t' | '\n' | '\r' => " ",
        // Tildes sueltas: macOS a veces entrega los nombres descompuestos (NFD).
        '\u{300}'..='\u{36f}' => "",
        _ => return None,
    })
}

/// Texto normalizado (minúsculas, sin tildes, espacios simples) con un mapa al original.
pub struct Norm<'a> {
    pub text: String,
    source: &'a str,
    map: Vec<usize>,
}

impl<'a> Norm<'a> {
    pub fn new(source: &'a str) -> Self {
        let mut text = String::with_capacity(source.len());
        let mut map = Vec::with_capacity(source.len() + 1);
        for (at, c) in source.char_indices() {
            for l in c.to_lowercase() {
                let mut buf = [0u8; 4];
                let s: &str = match fold(l) {
                    Some(s) => s,
                    None => l.encode_utf8(&mut buf),
                };
                for ch in s.chars() {
                    if ch == ' ' && (text.is_empty() || text.ends_with(' ')) {
                        continue;
                    }
                    text.push(ch);
                    map.extend(std::iter::repeat_n(at, ch.len_utf8()));
                }
            }
        }
        while text.ends_with([' ', '.', '!', '?', '…', ',', ';']) {
            let c = text.pop().unwrap();
            map.truncate(map.len() - c.len_utf8());
        }
        map.push(source.len());
        Self { text, source, map }
    }

    /// Parte del texto original que corresponde a un tramo normalizado.
    pub fn original(&self, start: usize, end: usize) -> &'a str {
        if start >= end {
            return "";
        }
        let from = self.map[start];
        let last = self.map[end - 1];
        let to = last + self.source[last..].chars().next().map_or(0, char::len_utf8);
        self.source[from..to].trim_matches(['"', '“', '”', '«', '»', ' '])
    }
}

pub fn normalize(s: &str) -> String {
    Norm::new(s).text
}

/// ¿Aparece `phrase` como palabra o frase completa en `text`? Los dos ya normalizados.
pub fn has_phrase(text: &str, phrase: &str) -> bool {
    if phrase.is_empty() {
        return false;
    }
    let mut from = 0;
    while let Some(i) = text[from..].find(phrase) {
        let (a, b) = (from + i, from + i + phrase.len());
        let left = text[..a].chars().next_back().is_none_or(|c| !c.is_alphanumeric());
        let right = text[b..].chars().next().is_none_or(|c| !c.is_alphanumeric());
        if left && right {
            return true;
        }
        from = a + text[a..].chars().next().map_or(1, char::len_utf8);
    }
    false
}

/// Corta sin partir letras y marca que se cortó.
pub fn clip(s: &str, max: usize) -> String {
    let flat = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if flat.chars().count() <= max {
        return flat;
    }
    let mut out: String = flat.chars().take(max).collect();
    out.push('…');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn conserva_el_original() {
        let n = Norm::new("¿Podés buscar  «Año Nuevo» en Google?");
        assert_eq!(n.text, "podes buscar \"ano nuevo\" en google");
        let i = n.text.find("\"ano nuevo\"").unwrap();
        assert_eq!(n.original(i, i + "\"ano nuevo\"".len()), "Año Nuevo");
    }

    #[test]
    fn tildes_descompuestas() {
        assert_eq!(normalize("Descripcio\u{301}n"), "descripcion");
        assert_eq!(normalize("Schließen"), "schliessen");
    }

    #[test]
    fn frases_enteras() {
        assert!(has_phrase("enviar ahora", "enviar"));
        assert!(!has_phrase("reenviarlo", "enviar"));
        assert!(has_phrase("don't save", "don't save"));
        assert!(!has_phrase("postal", "post"));
    }
}
