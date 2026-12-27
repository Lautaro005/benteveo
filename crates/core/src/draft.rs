//! De quién es el texto que ya hay en un campo largo. Una nota o un documento ajeno no se toca
//! sin que el usuario lo pida o lo confirme: lo decide el código, no el modelo.

use crate::text::normalize;
use std::collections::HashSet;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    Empty,
    /// Escrito por Benteveo en este pedido, y ya dice eso.
    Same,
    /// Escrito por Benteveo, y lo nuevo es una versión corregida.
    Rewrite,
    /// Escrito por Benteveo, y lo nuevo es la continuación.
    Append,
    Other,
}

/// Qué parte de las palabras coincide.
fn alike(a: &str, b: &str) -> f32 {
    let words = |t: &str| normalize(t).split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(String::from).collect::<HashSet<_>>();
    let (a, b) = (words(a), words(b));
    let most = a.len().max(b.len());
    if most == 0 { 0.0 } else { a.intersection(&b).count() as f32 / most as f32 }
}

/// Todo lo que hay lo escribió Benteveo. Se tolera una palabra cambiada por el autocorrector.
pub fn mine(existing: &str, typed: &[String]) -> bool {
    let size = existing.chars().count();
    (0..typed.len()).any(|i| {
        let ours = typed[i..].join("\n");
        // La lectura de un texto largo viene recortada: lo que se ve tiene que ser el comienzo de lo propio.
        if let Some(seen) = existing.strip_suffix('…') {
            return normalize(&ours).starts_with(&normalize(seen));
        }
        ours.chars().count().abs_diff(size) <= 2 + size / 10 && alike(existing, &ours) >= 0.8
    })
}

pub fn place(existing: &str, typed: &[String], new: &str) -> Place {
    if existing.trim().is_empty() {
        return Place::Empty;
    }
    if !mine(existing, typed) {
        return Place::Other;
    }
    let last = typed.last().map_or("", String::as_str);
    if normalize(existing).contains(&normalize(new)) {
        Place::Same
    } else if alike(last, new) >= 0.5 {
        Place::Rewrite
    } else {
        Place::Append
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text::clip;

    #[test]
    fn distingue_lo_propio_de_lo_ajeno() {
        let t = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let martes = "Prueba: reunión el martes";
        assert_eq!(place("", &[], martes), Place::Empty);
        assert_eq!(place("Ideas para el viaje", &[], martes), Place::Other);
        assert_eq!(place("Ideas para el viaje", &t(&[martes]), martes), Place::Other);
        // Lo propio pegado a algo ajeno sigue siendo ajeno.
        assert_eq!(place(&format!("Ideas para el viaje a Salta en enero\n{martes}"), &t(&[martes]), martes), Place::Other);
        assert_eq!(place(martes, &t(&[martes]), martes), Place::Same);
        assert_eq!(place(martes, &t(&[martes]), "Prueba: reunión el jueves"), Place::Rewrite);
        assert_eq!(place(martes, &t(&[martes]), "Llevar los planos impresos"), Place::Append);
        let long = "palabra distinta ".repeat(40);
        assert!(mine(&clip(&long, 400), &t(&[&long])) && !mine(&clip(&"otra cosa ajena ".repeat(40), 400), &t(&[&long])));
    }
}
