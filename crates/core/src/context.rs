//! Reparto del contexto real del modelo. Cada parte tiene un tope, así el pedido y las correcciones
//! entran siempre enteros y queda lugar para contestar.

use crate::{models::Window, text::clip};
use serde::Serialize;

/// Lo que se le deja al modelo para contestar, en tokens.
pub const REPLY: u32 = 260;
/// Letras por token hasta que se mide con cada modelo. Prudente: el texto real rinde más.
pub const DENSITY: f32 = 3.0;
/// Tokens de las pistas del momento y de lo que agrega la plantilla de cada modelo.
const EXTRAS: f32 = 340.0;
/// Con menos pantalla que esto no se puede trabajar.
const LEAST: usize = 700;
/// Letras de un pedido común con alguna corrección.
const USUAL: usize = 500;

/// Topes en letras, salvo que diga otra cosa.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Budget {
    /// Opciones de menú de la app.
    pub commands: usize,
    /// La pantalla, recién leída.
    pub screen: usize,
    /// Cuánto pueden sumar los cambios de la pantalla antes de leerla de nuevo.
    pub grow: usize,
    pub steps: usize,
    pub memory: usize,
}

impl Budget {
    /// Más que esto no ayuda y se nota en la velocidad.
    pub const WIDE: Budget = Budget { commands: 3000, screen: 6000, grow: 3000, steps: 1500, memory: 480 };

    /// `rules` son las instrucciones y `said` todo lo que dijo el usuario, en letras. Nada si no entra.
    pub fn new(w: Window, density: f32, rules: usize, said: usize) -> Option<Budget> {
        // Un pedido de largo común reparte siempre igual: así lo leído al abrir la barra sigue sirviendo.
        let free = (w.tokens as f32 - REPLY as f32 - EXTRAS) * density - (rules + said.max(USUAL)) as f32;
        if free < LEAST as f32 {
            return None;
        }
        let max = Budget::WIDE;
        let free = free as usize;
        let (memory, steps) = ((free / 12).min(max.memory), (free / 7).min(max.steps));
        let rest = free - memory - steps;
        // De a escalones, para que un cambio chico en la medida no obligue a leer todo otra vez.
        let round = |n: usize| n / 250 * 250;
        let commands = round((rest / 4).min(max.commands));
        let screen = round(((rest - commands) * 2 / 3).min(max.screen));
        (screen >= LEAST).then_some(Budget { commands, screen, grow: screen / 2, steps, memory })
    }
}

/// En qué se fue el contexto de un pedido, en tokens.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
pub struct Parts {
    pub rules: u32,
    pub screen: u32,
    pub memory: u32,
    /// El pedido, las correcciones y los pasos hechos.
    pub task: u32,
    pub reply: u32,
}

impl Parts {
    /// Reparte lo que informó el servidor según el largo de cada parte.
    pub fn split(prompt: u32, reply: u32, rules: usize, screen: usize, memory: usize, task: usize) -> Parts {
        let all = (rules + screen + memory + task).max(1) as f32;
        let part = |n: usize| (n as f32 / all * prompt as f32).round() as u32;
        let (rules, screen, memory) = (part(rules), part(screen), part(memory));
        Parts { rules, screen, memory, task: prompt.saturating_sub(rules + screen + memory), reply }
    }
}

/// Lo que más importa de un paso viejo: lo que se escribió y lo que el usuario no quiso, después a
/// dónde se fue. Un desplazamiento no le cambia nada a lo que falta.
fn weight(step: &str) -> u8 {
    let starts = |l: &[&str]| l.iter().any(|x| step.starts_with(x));
    if starts(&["typed"]) || step.contains("the user said no") {
        3
    } else if starts(&["opened", "ran", "closed"]) || step.contains(": failed") {
        2
    } else if starts(&["pressed", "showed"]) && !step.ends_with("no visible effect") {
        1
    } else {
        0
    }
}

/// Los pasos hechos, una línea por paso. Cuando no entran, los más viejos se juntan en una sola
/// línea, sin llamar al modelo. Devuelve también cuántos se juntaron.
pub fn steps(history: &[String], cap: usize) -> (String, usize) {
    let line = |s: &str| format!("\n- {s}");
    if history.iter().map(|h| h.len() + 3).sum::<usize>() <= cap {
        return (history.iter().map(|h| line(h)).collect(), 0);
    }
    let short = |h: &str| if h.len() + 3 > cap / 3 { clip(h, (cap / 3).saturating_sub(12) / 2) } else { h.to_string() };
    let (mut last, mut size) = (vec![], 0);
    for h in history.iter().rev() {
        let l = line(&short(h));
        if last.len() >= 2 && size + l.len() > cap * 6 / 10 {
            break;
        }
        size += l.len();
        last.push(l);
    }
    last.reverse();
    let old = &history[..history.len() - last.len()];
    // Lo repetido se cuenta una vez.
    let mut items: Vec<(String, usize, u8)> = vec![];
    for h in old {
        let h = clip(h.strip_suffix(": ok").unwrap_or(h), 90);
        match items.iter_mut().find(|x| x.0 == h) {
            Some(x) => x.1 += 1,
            None => items.push((h.clone(), 1, weight(&h))),
        }
    }
    let say = |x: &(String, usize, u8)| if x.1 > 1 { format!("{} ({} times)", x.0, x.1) } else { x.0.clone() };
    let mut order: Vec<usize> = (0..items.len()).collect();
    order.sort_by_key(|&i| (std::cmp::Reverse(items[i].2), std::cmp::Reverse(i)));
    let mut room = cap.saturating_sub(size + 64);
    let mut keep = vec![];
    for i in order {
        let n = say(&items[i]).len() + 2;
        if n <= room {
            room -= n;
            keep.push(i);
        }
    }
    keep.sort_unstable();
    let mut told: Vec<String> = keep.iter().map(|&i| say(&items[i])).collect();
    let left: usize = items.iter().enumerate().filter(|x| !keep.contains(&x.0)).map(|x| x.1.1).sum();
    if left > 0 {
        told.push(format!("{left} smaller steps"));
    }
    (format!("\n- (first {}) {}{}", old.len(), told.join("; "), last.concat()), old.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn w(tokens: u32) -> Window {
        Window { tokens, known: true }
    }

    #[test]
    fn reparte_segun_el_contexto_real() {
        // Con lugar de sobra no se gasta más: cada letra nueva cuesta tiempo.
        assert_eq!(Budget::new(w(65536), 3.0, 3100, 60), Some(Budget::WIDE));
        let small = Budget::new(w(4096), 3.0, 3100, 60).unwrap();
        assert!(small.screen > 2000 && small.screen < 6000 && small.steps > 500, "{small:?}");
        // Todo junto nunca pasa del contexto.
        let read = |density, said| Budget::new(w(4096), density, 3100, said).map(|b| (b.commands, b.screen));
        assert_eq!(read(3.0, 20), read(3.02, 400));
        for tokens in (1000..20000).step_by(250) {
            for said in [20, 900, 5000] {
                if let Some(b) = Budget::new(w(tokens), 3.0, 3100, said) {
                    let sum = b.commands + b.screen + b.grow + b.steps + b.memory + 3100 + said;
                    assert!(sum as f32 / 3.0 + (REPLY as f32) + EXTRAS <= tokens as f32 + 1.0, "{tokens} {b:?}");
                }
            }
        }
        // Ni un contexto mínimo ni un pedido larguísimo se recortan en silencio.
        assert!(Budget::new(w(1500), 3.0, 3100, 60).is_none() && Budget::new(w(4096), 3.0, 3100, 9000).is_none());
    }

    #[test]
    fn junta_los_pasos_viejos() {
        let few = ["opened app Notas: ok", "ran \"New Note\": ok"].map(String::from);
        assert_eq!(steps(&few, 400), ("\n- opened app Notas: ok\n- ran \"New Note\": ok".into(), 0));
        let mut h: Vec<String> = vec!["opened app Notas: ok".into(), "typed \"lista del súper\" in textarea \"Nota\": ok".into(), "pressed button \"Enviar\": the user said no".into()];
        for i in 0..30 {
            h.push("scrolled down: ok".into());
            h.push(format!("pressed row \"Fila {i}\": ok"));
        }
        for cap in [214, 400, 800, 1500] {
            let (s, folded) = steps(&h, cap);
            assert!(s.len() <= cap + 8, "{cap}: {} {s}", s.len());
            assert!(folded > 20 && s.contains(&format!("(first {folded})")), "{cap}: {s}");
            assert!(s.ends_with("- pressed row \"Fila 29\": ok"), "{s}");
        }
        // Lo escrito y lo que el usuario no quiso no se pierden; lo repetido se cuenta.
        let s = steps(&h, 600).0;
        assert!(s.contains("lista del súper") && s.contains("the user said no") && s.contains("opened app Notas") && s.contains("smaller steps"), "{s}");
        assert!(steps(&h, 1500).0.contains("times)"));
    }

    #[test]
    fn el_detalle_suma_lo_que_informo_el_servidor() {
        let p = Parts::split(1000, 40, 300, 500, 50, 150);
        assert_eq!((p.rules, p.screen, p.memory, p.task, p.reply), (300, 500, 50, 150, 40));
    }
}
