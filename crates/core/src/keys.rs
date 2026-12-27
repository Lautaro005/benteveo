//! Atajos de teclado: «comando shift t», «cmd+t», «enter».

use crate::text::normalize;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Chord {
    pub cmd: bool,
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub key: String,
}

const NAMED: &[(&str, &[&str])] = &[
    ("return", &["return", "enter", "intro", "entrer", "entree", "invio", "eingabe", "retorno"]),
    ("escape", &["escape", "esc", "echap"]),
    ("tab", &["tab", "tabulador", "tabulation"]),
    ("space", &["space", "espacio", "espaco", "espace", "spazio", "leertaste", "barra"]),
    ("delete", &["delete", "backspace", "borrar", "retroceso", "apagar", "effacer", "cancella", "loschen"]),
    ("forward_delete", &["forward_delete", "suprimir", "supr", "del"]),
    ("up", &["up", "arriba", "cima", "haut", "su", "hoch"]),
    ("down", &["down", "abajo", "baixo", "bas", "giu", "runter"]),
    ("left", &["left", "izquierda", "esquerda", "gauche", "sinistra", "links"]),
    ("right", &["right", "derecha", "direita", "droite", "destra", "rechts"]),
    ("home", &["home", "inicio"]),
    ("end", &["end", "fin"]),
    ("page_up", &["page_up", "pageup"]),
    ("page_down", &["page_down", "pagedown"]),
];

impl Chord {
    pub fn parse(s: &str) -> Option<Chord> {
        let norm = normalize(s).replace(" + ", "+");
        let mut c = Chord::default();
        for part in norm.split(['+', ' ']).filter(|p| !p.is_empty()) {
            match part {
                "cmd" | "command" | "comando" | "commande" | "befehl" | "meta" | "⌘" => c.cmd = true,
                "ctrl" | "control" | "controle" | "controllo" | "strg" | "⌃" => c.ctrl = true,
                "alt" | "option" | "opcion" | "opcao" | "opzione" | "opt" | "⌥" => c.alt = true,
                "shift" | "mayus" | "mayusculas" | "maj" | "maiusc" | "umschalt" | "⇧" => c.shift = true,
                _ if !c.key.is_empty() => return None,
                _ => {
                    let named = NAMED.iter().find(|(_, names)| names.contains(&part)).map(|(k, _)| k.to_string());
                    let is_f = part.strip_prefix('f').and_then(|n| n.parse::<u8>().ok()).is_some_and(|n| (1..=12).contains(&n));
                    c.key = match named {
                        Some(k) => k,
                        None if part.chars().count() == 1 || is_f => part.to_string(),
                        None => return None,
                    };
                }
            }
        }
        (!c.key.is_empty()).then_some(c)
    }

    pub fn modified(&self) -> bool {
        self.cmd || self.ctrl || self.alt
    }

    /// Como lo escribe macOS: ⇧⌘T.
    pub fn pretty(&self) -> String {
        let mut s = String::new();
        for (on, m) in [(self.ctrl, "⌃"), (self.alt, "⌥"), (self.shift, "⇧"), (self.cmd, "⌘")] {
            if on {
                s.push_str(m);
            }
        }
        s.push_str(&match self.key.as_str() {
            "return" => "↩".to_string(),
            "escape" => "Esc".into(),
            "tab" => "⇥".into(),
            "space" => "␣".into(),
            "delete" => "⌫".into(),
            "up" => "↑".into(),
            "down" => "↓".into(),
            "left" => "←".into(),
            "right" => "→".into(),
            k => k.to_uppercase(),
        });
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entiende_atajos() {
        let c = Chord::parse("Comando Shift T").unwrap();
        assert!(c.cmd && c.shift && c.key == "t");
        assert_eq!(c.pretty(), "⇧⌘T");
        assert_eq!(Chord::parse("intro").unwrap().key, "return");
        assert_eq!(Chord::parse("cmd+f5").unwrap().key, "f5");
        assert!(Chord::parse("el botón azul").is_none());
        assert!(Chord::parse("cmd").is_none());
    }
}
