//! Opciones de los menús de una app, leídas sin abrirlos. Con ellas el modelo elige
//! «Nueva carpeta» por su nombre en vez de adivinar un atajo de teclado.

use crate::ax::Ax;
use benteveo_core::{i18n::known_command, prompt::MENU_FROM, safety::aimed_at_ai, text::clip, types::Command};
use std::{
    collections::{HashMap, HashSet},
    time::{Duration, Instant},
};

/// Más opciones no ayudan a elegir y hacen más lenta la primera lectura del modelo.
const TOP: usize = 64;
const PER_MENU: usize = 20;
/// Las agrega el sistema en todas las apps y no sirven para un pedido.
const NOISE: &[&str] = &["startDictation:", "orderFrontCharacterPalette:", "_performClose:"];

/// «Comprimir “lista.txt”» cambia con cada archivo elegido, y obligaría al modelo a releer la lista.
fn plain(name: &str) -> String {
    let mut out = String::new();
    let mut inside = false;
    for c in name.trim().chars() {
        match c {
            '“' | '«' | '„' if !inside => {
                inside = true;
                out.push('…');
            }
            '”' | '»' | '“' if inside => inside = false,
            _ if !inside => out.push(c),
            _ => {}
        }
    }
    out.trim_end_matches(" …").trim().to_string()
}

pub struct Menus {
    pub list: Vec<Command>,
    items: Vec<(Ax, Ax)>,
}

impl Menus {
    /// Lee la barra de menús. Los nombres cambian poco, así que se guarda por app.
    pub fn read(app: &Ax, cap: Duration) -> Menus {
        let from = Instant::now();
        let mut m = Menus { list: vec![], items: vec![] };
        let Some(bar) = app.child("AXMenuBar") else { return m };
        let mut seen = HashSet::new();
        // El primero es el menú Apple y el segundo el de la propia app: ocultar, salir, servicios.
        for top in bar.list("AXChildren", 14).into_iter().skip(2) {
            let Some(menu) = top.list("AXChildren", 1).into_iter().next() else { continue };
            let mut found: Vec<(String, String, Ax)> = vec![];
            let mut last = String::new();
            for i in menu.list("AXChildren", 60) {
                if from.elapsed() > cap {
                    break;
                }
                let name = i.string("AXTitle").unwrap_or_default();
                // Un submenú no se puede elegir directo. Los separadores no tienen nombre.
                if name.trim().is_empty() || !i.list("AXChildren", 1).is_empty() {
                    continue;
                }
                let id = i.string("AXIdentifier").unwrap_or_default();
                // Las alternativas aparecen solo con Opción apretada: el usuario no las ve.
                if NOISE.contains(&id.as_str()) || i.child("AXMenuItemPrimaryUIElement").is_some_and(|p| p.0 != i.0) {
                    continue;
                }
                // Con el menú sin abrir, algunas no dicen que son alternativas: se nota porque siguen a otra con la misma tecla.
                let key = i.string("AXMenuItemCmdChar").unwrap_or_default();
                let twin = !key.is_empty() && key == last;
                last = key;
                let name = plain(&name);
                if (twin && !known_command(&name)) || name.is_empty() {
                    continue;
                }
                found.push((id, name, i));
            }
            let mut times: HashMap<&str, usize> = HashMap::new();
            for (id, ..) in &found {
                *times.entry(id.as_str()).or_default() += 1;
            }
            // Muchas opciones con el mismo origen son una lista del usuario (historial, marcadores,
            // ventanas abiertas): no son funciones de la app y no hace falta mostrárselas al modelo.
            let own: HashSet<String> = times.iter().filter(|(id, n)| !id.is_empty() && **n > 3).map(|(id, _)| id.to_string()).collect();
            for (at, (_, name, i)) in found.into_iter().filter(|(id, ..)| !own.contains(id)).enumerate() {
                if (at >= PER_MENU || m.list.len() >= TOP) && !known_command(&name) {
                    continue;
                }
                if aimed_at_ai(&name) || !seen.insert(name.clone()) {
                    continue;
                }
                m.list.push(Command { n: MENU_FROM + m.list.len() as u32, name: clip(&name, 48) });
                m.items.push((i, top.clone()));
            }
        }
        m
    }

    pub fn get(&self, n: u32) -> Option<&Ax> {
        self.items.get(n.checked_sub(MENU_FROM)? as usize).map(|x| &x.0)
    }
    /// El menú de la barra donde está esa opción.
    pub fn top(&self, n: u32) -> Option<&Ax> {
        self.items.get(n.checked_sub(MENU_FROM)? as usize).map(|x| &x.1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn el_nombre_no_depende_de_lo_elegido() {
        assert_eq!(plain("Compress “lista.txt”"), "Compress");
        assert_eq!(plain("Copy “a b.txt” as Pathname"), "Copy … as Pathname");
        assert_eq!(plain("Comprimir «lista.txt»"), "Comprimir");
        assert_eq!(plain("„lista.txt“ komprimieren"), "… komprimieren");
        assert_eq!(plain("Print…"), "Print…");
    }
}
