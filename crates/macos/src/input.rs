//! Mouse y teclado simulados. Todo evento propio lleva una marca para no confundirlo con el usuario.

use benteveo_core::keys::Chord;
use objc2_core_foundation::{CFRetained, CGPoint};
use objc2_core_graphics::{
    CGAssociateMouseAndMouseCursorPosition, CGError, CGEvent, CGEventField, CGEventFlags, CGEventSource, CGEventSourceStateID, CGEventTapLocation, CGEventType, CGMouseButton, CGScrollEventUnit,
    CGWarpMouseCursorPosition,
};
use std::{collections::HashMap, time::Duration};
use tokio_util::sync::CancellationToken;

/// «BENTEVEO» en bytes.
pub const MARK: i64 = i64::from_be_bytes(*b"BENTEVEO");

#[link(name = "Carbon", kind = "framework")]
unsafe extern "C" {
    fn IsSecureEventInputEnabled() -> u8;
}

/// Alguna app pidió entrada segura: hay un campo de contraseña activo.
pub fn secure_input() -> bool {
    unsafe { IsSecureEventInputEnabled() != 0 }
}

fn source() -> Option<CFRetained<CGEventSource>> {
    CGEventSource::new(CGEventSourceStateID::Private)
}

fn send(e: &CGEvent) {
    CGEvent::set_integer_value_field(Some(e), CGEventField::EventSourceUserData, MARK);
    CGEvent::post(CGEventTapLocation::HIDEventTap, Some(e));
}

/// Separación mínima entre eventos: sin esto, algunas apps pierden teclas.
fn gap() {
    std::thread::sleep(Duration::from_millis(3));
}

pub fn pointer() -> CGPoint {
    CGEvent::location(CGEvent::new(None).as_deref())
}

pub fn click(x: f64, y: f64, times: i64, stop: &CancellationToken) -> bool {
    let back = pointer();
    let at = CGPoint { x, y };
    let src = source();
    let mouse = |t: CGEventType, n: i64| {
        if let Some(e) = CGEvent::new_mouse_event(src.as_deref(), t, at, CGMouseButton::Left) {
            CGEvent::set_integer_value_field(Some(&e), CGEventField::MouseEventClickState, n);
            CGEvent::set_flags(Some(&e), CGEventFlags(0));
            send(&e);
        }
    };
    if stop.is_cancelled() {
        return false;
    }
    mouse(CGEventType::MouseMoved, 0);
    gap();
    for n in 1..=times {
        if stop.is_cancelled() {
            break;
        }
        // Todo «apretar» lleva su «soltar», aunque se frene en el medio.
        mouse(CGEventType::LeftMouseDown, n);
        gap();
        mouse(CGEventType::LeftMouseUp, n);
        gap();
    }
    // El puntero del usuario vuelve a donde estaba.
    let _: CGError = CGWarpMouseCursorPosition(back);
    let _: CGError = CGAssociateMouseAndMouseCursorPosition(true);
    !stop.is_cancelled()
}

/// Entrada sin la marca de Benteveo, como si fuera del usuario. Solo para medir el frenado.
pub mod rehearse {
    use super::*;

    pub fn escape() {
        for down in [true, false] {
            if let Some(e) = CGEvent::new_keyboard_event(source().as_deref(), 53, down) {
                CGEvent::set_flags(Some(&e), CGEventFlags(0));
                CGEvent::post(CGEventTapLocation::HIDEventTap, Some(&e));
            }
        }
    }

    /// Un clic en cualquier parte. El mouse vuelve a donde estaba.
    pub fn click(x: f64, y: f64) {
        let back = pointer();
        for (kind, p) in [(CGEventType::MouseMoved, CGPoint { x, y }), (CGEventType::LeftMouseDown, CGPoint { x, y }), (CGEventType::LeftMouseUp, CGPoint { x, y }), (CGEventType::MouseMoved, back)] {
            if let Some(e) = CGEvent::new_mouse_event(source().as_deref(), kind, p, CGMouseButton::Left) {
                CGEvent::post(CGEventTapLocation::HIDEventTap, Some(&e));
            }
            std::thread::sleep(std::time::Duration::from_millis(30));
        }
    }

    /// Lleva el mouse a un lugar y lo deja ahí.
    pub fn hover(x: f64, y: f64) {
        if let Some(e) = CGEvent::new_mouse_event(source().as_deref(), CGEventType::MouseMoved, CGPoint { x, y }, CGMouseButton::Left) {
            CGEvent::post(CGEventTapLocation::HIDEventTap, Some(&e));
        }
    }

    /// Un empujón al mouse, sin moverlo de lugar.
    pub fn nudge() {
        if let Some(e) = CGEvent::new_mouse_event(source().as_deref(), CGEventType::MouseMoved, pointer(), CGMouseButton::Left) {
            CGEvent::set_integer_value_field(Some(&e), CGEventField::MouseEventDeltaX, 20);
            CGEvent::post(CGEventTapLocation::HIDEventTap, Some(&e));
        }
    }
}

pub fn wheel(x: f64, y: f64, lines: i32) {
    if let Some(e) = CGEvent::new_scroll_wheel_event2(source().as_deref(), CGScrollEventUnit::Line, 1, lines, 0, 0) {
        CGEvent::set_location(Some(&e), CGPoint { x, y });
        send(&e);
    }
}

fn stroke(code: u16, flags: CGEventFlags) {
    let src = source();
    for down in [true, false] {
        if let Some(e) = CGEvent::new_keyboard_event(src.as_deref(), code, down) {
            CGEvent::set_flags(Some(&e), flags);
            send(&e);
            gap();
        }
    }
}

/// Escribe de a tramos, mirando entre tramo y tramo si hay que frenar.
pub fn text(s: &str, chunk: usize, newline: u16, newline_flags: CGEventFlags, stop: &CancellationToken) -> bool {
    for (i, line) in s.split('\n').enumerate() {
        if i > 0 {
            stroke(newline, newline_flags);
        }
        let chars: Vec<char> = line.chars().collect();
        for part in chars.chunks(chunk) {
            if stop.is_cancelled() || secure_input() {
                return false;
            }
            let u: Vec<u16> = part.iter().collect::<String>().encode_utf16().collect();
            let src = source();
            for down in [true, false] {
                if let Some(e) = CGEvent::new_keyboard_event(src.as_deref(), 0, down) {
                    CGEvent::set_flags(Some(&e), CGEventFlags(0));
                    // SAFETY: puntero y largo salen del mismo vector.
                    unsafe { CGEvent::keyboard_set_unicode_string(Some(&e), u.len() as _, u.as_ptr()) };
                    send(&e);
                }
            }
            gap();
        }
    }
    !stop.is_cancelled()
}

pub const RETURN: u16 = 36;
pub const SHIFT: CGEventFlags = CGEventFlags::MaskShift;

const NAMED: &[(&str, u16)] = &[
    ("return", 36),
    ("tab", 48),
    ("space", 49),
    ("delete", 51),
    ("escape", 53),
    ("forward_delete", 117),
    ("home", 115),
    ("end", 119),
    ("page_up", 116),
    ("page_down", 121),
    ("left", 123),
    ("right", 124),
    ("down", 125),
    ("up", 126),
    ("f1", 122),
    ("f2", 120),
    ("f3", 99),
    ("f4", 118),
    ("f5", 96),
    ("f6", 97),
    ("f7", 98),
    ("f8", 100),
    ("f9", 101),
    ("f10", 109),
    ("f11", 103),
    ("f12", 111),
];

/// Qué tecla física da cada letra en el teclado que tiene puesto el usuario.
pub struct Keymap(HashMap<String, u16>);

impl Keymap {
    pub fn read() -> Keymap {
        let mut m: HashMap<String, u16> = HashMap::new();
        for code in 0..51u16 {
            if matches!(code, 36 | 48 | 49 | 51) {
                continue;
            }
            let Some(e) = CGEvent::new_keyboard_event(None, code, true) else { continue };
            CGEvent::set_flags(Some(&e), CGEventFlags(0));
            let (mut buf, mut n) = ([0u16; 4], 0);
            // SAFETY: el largo máximo es el del arreglo.
            unsafe { CGEvent::keyboard_get_unicode_string(Some(&e), 4, &mut n, buf.as_mut_ptr()) };
            let s = String::from_utf16_lossy(&buf[..n as usize]).to_lowercase();
            if s.chars().count() == 1 && !s.chars().any(char::is_control) {
                m.entry(s).or_insert(code);
            }
        }
        // Respaldo con la distribución de EE. UU. si el teclado no escribe letras latinas.
        for (i, c) in "asdfhgzxcv\u{0}bqweryt123465=97-80]ou[ip\u{0}lj'k;\\,/nm.".chars().enumerate() {
            if c != '\u{0}' {
                m.entry(c.to_string()).or_insert(i as u16);
            }
        }
        for (k, c) in NAMED {
            m.insert(k.to_string(), *c);
        }
        Keymap(m)
    }

    pub fn press(&self, c: &Chord) -> bool {
        let Some(code) = self.0.get(&c.key) else { return false };
        let mut f = CGEventFlags(0);
        for (on, m) in [(c.cmd, CGEventFlags::MaskCommand), (c.ctrl, CGEventFlags::MaskControl), (c.alt, CGEventFlags::MaskAlternate), (c.shift, CGEventFlags::MaskShift)] {
            if on {
                f |= m;
            }
        }
        // Las flechas y teclas de función llevan esta marca en un teclado real.
        if *code >= 96 {
            f |= CGEventFlags::MaskSecondaryFn;
        }
        stroke(*code, f);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn el_teclado_tiene_letras_y_teclas() {
        let k = Keymap::read();
        for c in ["a", "c", "l", "n", "t", "v", "w", "z", "return", "escape", "f5"] {
            assert!(k.0.contains_key(c), "{c}");
        }
    }
}
