//! Lo que el modelo ya leyó de la pantalla. Un modelo local tarda unos 3,5 ms por palabra nueva:
//! entre un paso y otro lo leído queda igual, con los mismos números, y solo se agrega qué cambió.

use crate::{context::Budget, prompt, types::Snapshot};
use std::{
    collections::{HashMap, VecDeque},
    fmt::Write,
};

#[derive(Default)]
pub struct View {
    text: String,
    /// Lo que se sabe del usuario. Se lee una vez y queda ahí.
    note: String,
    head: String,
    window: String,
    /// Número y renglón de cada elemento.
    lines: Vec<(u32, String)>,
    next: u32,
    /// Hasta dónde puede crecer antes de que convenga leer todo de nuevo.
    limit: usize,
}

impl View {
    pub fn knowing(note: String) -> View {
        View { note, ..Default::default() }
    }

    /// Cuánto ocupa lo que se sabe del usuario.
    pub fn known(&self) -> usize {
        self.note.len()
    }

    /// Texto de la pantalla para el modelo. Cambia los números de `s` por los que el modelo ya conoce.
    pub fn show(&mut self, s: &mut Snapshot, budget: &Budget) -> &str {
        if self.text.is_empty() || self.limit > self.most(budget) || !self.update(s) {
            self.text = prompt::opening(s, budget.screen) + &self.note;
            self.head = prompt::head(s);
            self.window = prompt::window(s);
            self.lines = s.elements.iter().filter_map(|e| Some((e.n, prompt::line(s, e)?))).collect();
            self.next = s.elements.iter().map(|e| e.n).max().unwrap_or(0) + 1;
            self.limit = (self.text.len() + budget.grow).min(self.most(budget));
        }
        &self.text
    }

    /// Lo más que puede ocupar con este reparto. El encabezado de cada parte va aparte.
    fn most(&self, budget: &Budget) -> usize {
        budget.commands + budget.screen + budget.grow + self.note.len() + 160
    }

    /// `false` si cambió tanto que es otra pantalla.
    fn update(&mut self, s: &mut Snapshot) -> bool {
        if self.head != prompt::head(s) {
            return false;
        }
        let mut free: HashMap<&str, VecDeque<u32>> = HashMap::new();
        for (n, l) in &self.lines {
            free.entry(l).or_default().push_back(*n);
        }
        let (mut ns, mut added, mut next) = (vec![], vec![], self.next);
        for e in &s.elements {
            let l = prompt::line(s, e);
            ns.push(l.as_deref().and_then(|l| free.get_mut(l)?.pop_front()));
        }
        let mut gone: Vec<u32> = free.into_values().flatten().collect();
        // Lo que solo cambió de valor, como un campo recién escrito, sigue siendo el mismo.
        let subject = |l: &str| l.rsplit_once("\" = \"").map_or(l.trim_end_matches(" disabled"), |x| x.0).trim_end_matches('"').to_string();
        for (e, n) in s.elements.iter().zip(&mut ns).filter(|x| x.1.is_none()) {
            let l = prompt::line(s, e);
            let same = l.as_ref().and_then(|l| {
                let i = gone.iter().position(|g| self.lines.iter().any(|(n, old)| n == g && subject(old) == subject(l)))?;
                Some(gone.swap_remove(i))
            });
            let k = same.unwrap_or_else(|| {
                next += 1;
                next - 1
            });
            added.extend(l.map(|l| (k, l)));
            *n = Some(k);
        }
        gone.sort_unstable();
        let window = prompt::window(s);
        let size: usize = added.iter().map(|x| x.1.len() + 5).sum::<usize>()
            + gone.len() * 4
            + if added.is_empty() { 0 } else { 26 }
            + if gone.is_empty() { 0 } else { 19 }
            + if window == self.window { 0 } else { window.len() + 5 };
        if gone.len() * 2 > self.lines.len() || next > prompt::MENU_FROM || self.text.len() + size > self.limit {
            return false;
        }
        for (e, n) in s.elements.iter_mut().zip(ns) {
            e.at = e.place();
            e.n = n.unwrap_or(0);
        }
        if window != self.window {
            let _ = writeln!(self.text, "Now {window}");
            self.window = window;
        }
        if !gone.is_empty() {
            let _ = writeln!(self.text, "Gone from SCREEN: {}", gone.iter().map(u32::to_string).collect::<Vec<_>>().join(" "));
        }
        if !added.is_empty() {
            self.text.push_str("New or changed on SCREEN:\n");
            for (n, l) in &added {
                let _ = writeln!(self.text, "{n} {l}");
            }
        }
        self.lines.retain(|x| gone.binary_search(&x.0).is_err() && added.iter().all(|a| a.0 != x.0));
        self.lines.extend(added);
        self.next = next;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{Element, Rect, Role};

    const B: Budget = Budget { screen: 999, grow: 500, ..Budget::WIDE };

    fn snap(names: &[&str]) -> Snapshot {
        let el =
            |(i, n): (usize, &&str)| Element { n: i as u32 + 1, at: 0, role: Role::Row, name: n.to_string(), value: None, rect: Rect::default(), selected: false, focused: false, disabled: false };
        Snapshot { app: "Notas".into(), window: "Notas".into(), elements: names.iter().enumerate().map(el).collect(), ..Default::default() }
    }
    fn ns(s: &Snapshot) -> Vec<(u32, u32)> {
        s.elements.iter().map(|e| (e.n, e.place())).collect()
    }

    #[test]
    fn lo_leido_no_cambia_y_lo_nuevo_va_al_final() {
        let mut v = View::default();
        let mut a = snap(&["uno", "dos", "dos", "tres"]);
        let first = v.show(&mut a, &B).to_string();
        assert_eq!(first, prompt::opening(&a, 999));
        // Aparece una fila arriba y se va «tres»: el resto conserva su número y sabe dónde está ahora.
        let mut b = snap(&["nueva", "uno", "dos", "dos"]);
        let second = v.show(&mut b, &B).to_string();
        assert!(second.starts_with(&first) && second.ends_with("Gone from SCREEN: 4\nNew or changed on SCREEN:\n5 row \"nueva\"\n"), "{second}");
        assert_eq!(ns(&b), [(5, 1), (1, 2), (2, 3), (3, 4)]);
        // Sin cambios no se agrega nada.
        assert_eq!(v.show(&mut snap(&["nueva", "uno", "dos", "dos"]), &B), second);
        // Un campo que cambió de valor conserva su número.
        let mut d = snap(&["nueva", "uno", "dos", "dos"]);
        d.elements[1].value = Some("lleno".into());
        assert!(v.show(&mut d, &B).ends_with("SCREEN:\n1 row \"uno\" = \"lleno\"\n"));
        assert_eq!(ns(&d), [(5, 1), (1, 2), (2, 3), (3, 4)]);
        d.elements.iter_mut().for_each(|e| (e.n, e.at) = (e.at, 0));
        d.elements[1].value = Some("otro".into());
        assert!(v.show(&mut d, &B).ends_with("SCREEN:\n1 row \"uno\" = \"otro\"\n") && d.elements[1].n == 1);
        // Otra pantalla se lee de cero.
        let mut c = snap(&["x", "y", "z"]);
        assert_eq!(v.show(&mut c, &B), prompt::opening(&snap(&["x", "y", "z"]), 999));
        assert_eq!(ns(&c), [(1, 1), (2, 2), (3, 3)]);
    }

    #[test]
    fn lo_que_se_sabe_del_usuario_se_lee_una_vez() {
        let mut v = View::knowing(prompt::about(&["se llama Martina".into()]));
        let first = v.show(&mut snap(&["uno", "dos", "tres"]), &B).to_string();
        // Lo leído al abrir la barra no cambia: el dato va después.
        assert!(first.starts_with(&prompt::opening(&snap(&["uno", "dos", "tres"]), 999)) && first.ends_with("REQUEST:\n- se llama Martina\n"), "{first}");
        let second = v.show(&mut snap(&["uno", "dos", "tres", "cuatro"]), &B).to_string();
        assert!(second.starts_with(&first) && second.matches("Martina").count() == 1);
    }

    #[test]
    fn no_crece_mas_que_el_reparto() {
        let small = Budget { commands: 100, screen: 700, grow: 350, ..Budget::WIDE };
        let mut v = View::default();
        let mut names: Vec<String> = (0..12).map(|i| format!("fila número {i}")).collect();
        for i in 0..60 {
            names[i % 12] = format!("fila cambiada {i}");
            let mut s = snap(&names.iter().map(String::as_str).collect::<Vec<_>>());
            s.window = format!("Ventana {i}");
            let n = v.show(&mut s, &small).len();
            assert!(n <= 100 + 700 + 350 + 160, "{n}");
        }
    }
}
