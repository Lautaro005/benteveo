//! Lectura del árbol de accesibilidad: qué hay en la ventana y dónde.

use benteveo_core::{
    text::{clip, normalize},
    types::{Element, Rect, Role},
};
use objc2_application_services::{AXCopyMultipleAttributeOptions, AXError, AXUIElement, AXValue, AXValueType};
use objc2_core_foundation::{CFArray, CFBoolean, CFNumber, CFRetained, CFString, CFType, CFURL, CGPoint, CGSize};
use std::{
    ptr::NonNull,
    sync::OnceLock,
    time::{Duration, Instant},
};

/// Referencia a un elemento de otra app.
#[derive(Clone)]
pub struct Ax(pub CFRetained<AXUIElement>);
// SAFETY: AXUIElement es un identificador inmutable; cada llamada es un mensaje a la otra app.
unsafe impl Send for Ax {}
unsafe impl Sync for Ax {}

/// Lo que se pide de cada nodo, en un solo viaje.
const ATTRS: [&str; 11] = ["AXRole", "AXSubrole", "AXTitle", "AXDescription", "AXValue", "AXEnabled", "AXPosition", "AXSize", "AXSelected", "AXFocused", "AXPlaceholderValue"];

struct Names(CFRetained<CFArray<CFString>>);
unsafe impl Send for Names {}
unsafe impl Sync for Names {}
static NAMES: OnceLock<Names> = OnceLock::new();

fn names() -> &'static CFArray {
    let n = NAMES.get_or_init(|| {
        let v: Vec<_> = ATTRS.iter().map(|a| CFString::from_str(a)).collect();
        Names(CFArray::from_retained_objects(&v))
    });
    // SAFETY: un arreglo de cadenas también es un arreglo de tipos CF.
    unsafe { &*(&*n.0 as *const CFArray<CFString>).cast() }
}

pub struct Node {
    pub role: String,
    pub sub: String,
    title: String,
    desc: String,
    value: Option<CFRetained<CFType>>,
    placeholder: String,
    pub rect: Option<Rect>,
    enabled: bool,
    selected: bool,
    focused: bool,
}

fn string(v: &CFType) -> Option<String> {
    v.downcast_ref::<CFString>().map(|s| s.to_string())
}

fn boolean(v: &CFType) -> Option<bool> {
    v.downcast_ref::<CFBoolean>().map(|b| b.as_bool()).or_else(|| v.downcast_ref::<CFNumber>().and_then(|n| n.as_i64()).map(|n| n != 0))
}

fn point(v: &CFType) -> Option<(f64, f64)> {
    let v = v.downcast_ref::<AXValue>()?;
    // SAFETY: el destino tiene el tipo que se pide, y se comprueba antes.
    unsafe {
        match v.r#type() {
            AXValueType::CGPoint => {
                let mut p = CGPoint::ZERO;
                v.value(AXValueType::CGPoint, NonNull::from(&mut p).cast()).then_some((p.x, p.y))
            }
            AXValueType::CGSize => {
                let mut s = CGSize::ZERO;
                v.value(AXValueType::CGSize, NonNull::from(&mut s).cast()).then_some((s.width, s.height))
            }
            _ => None,
        }
    }
}

impl Ax {
    pub fn app(pid: i32) -> Ax {
        // SAFETY: cualquier pid es válido; si no existe, las llamadas fallan.
        let a = Ax(unsafe { AXUIElement::new_application(pid) });
        a.timeout(0.25);
        a
    }

    pub fn timeout(&self, s: f32) {
        unsafe { self.0.set_messaging_timeout(s) };
    }

    pub fn get(&self, name: &str) -> Option<CFRetained<CFType>> {
        let mut out: *const CFType = std::ptr::null();
        // SAFETY: `out` recibe una referencia ya retenida.
        unsafe {
            let e = self.0.copy_attribute_value(&CFString::from_str(name), NonNull::from(&mut out));
            if e != AXError::Success {
                return None;
            }
            NonNull::new(out.cast_mut()).map(|p| CFRetained::from_raw(p))
        }
    }

    pub fn child(&self, name: &str) -> Option<Ax> {
        self.get(name)?.downcast::<AXUIElement>().ok().map(Ax)
    }
    pub fn string(&self, name: &str) -> Option<String> {
        self.get(name).and_then(|v| string(&v))
    }
    pub fn flag(&self, name: &str) -> Option<bool> {
        self.get(name).and_then(|v| boolean(&v))
    }
    pub fn url(&self, name: &str) -> Option<String> {
        let v = self.get(name)?;
        v.downcast_ref::<CFURL>().map(|u| u.string().to_string()).or_else(|| string(&v))
    }

    pub fn list(&self, name: &str, max: isize) -> Vec<Ax> {
        let mut out: *const CFArray = std::ptr::null();
        // SAFETY: igual que en `get`; el arreglo trae elementos de accesibilidad.
        unsafe {
            if self.0.copy_attribute_values(&CFString::from_str(name), 0, max, NonNull::from(&mut out)) != AXError::Success {
                return vec![];
            }
            let Some(p) = NonNull::new(out.cast_mut()) else { return vec![] };
            let a: CFRetained<CFArray<CFType>> = CFRetained::from_raw(p.cast());
            a.iter().filter_map(|x| x.downcast::<AXUIElement>().ok().map(Ax)).collect()
        }
    }

    pub fn set(&self, name: &str, v: &CFType) -> bool {
        unsafe { self.0.set_attribute_value(&CFString::from_str(name), v) == AXError::Success }
    }
    pub fn set_flag(&self, name: &str, v: bool) -> bool {
        self.set(name, CFBoolean::new(v))
    }

    /// Ubica una ventana. Solo lo usan las pruebas, con las que abrieron ellas.
    pub fn place(&self, r: Rect) {
        let (mut p, mut s) = (CGPoint { x: r.x, y: r.y }, CGSize { width: r.w, height: r.h });
        // SAFETY: cada valor es del tipo que se dice.
        let v = unsafe { [("AXPosition", AXValue::new(AXValueType::CGPoint, NonNull::from(&mut p).cast())), ("AXSize", AXValue::new(AXValueType::CGSize, NonNull::from(&mut s).cast()))] };
        for (name, v) in v {
            if let Some(v) = v {
                self.set(name, &v);
            }
        }
    }

    pub fn settable(&self, name: &str) -> bool {
        let mut y = 0u8;
        unsafe { self.0.is_attribute_settable(&CFString::from_str(name), NonNull::from(&mut y)) == AXError::Success && y != 0 }
    }

    /// Sin respuesta a tiempo cuenta como hecho: algunas apps contestan recién cuando cierran un diálogo.
    pub fn perform(&self, action: &str) -> bool {
        let e = unsafe { self.0.perform_action(&CFString::from_str(action)) };
        e == AXError::Success || e == AXError::CannotComplete
    }

    pub fn actions(&self) -> Vec<String> {
        let mut out: *const CFArray = std::ptr::null();
        unsafe {
            if self.0.copy_action_names(NonNull::from(&mut out)) != AXError::Success {
                return vec![];
            }
            let Some(p) = NonNull::new(out.cast_mut()) else { return vec![] };
            let a: CFRetained<CFArray<CFType>> = CFRetained::from_raw(p.cast());
            a.iter().filter_map(|x| string(&x)).collect()
        }
    }

    pub fn node(&self) -> Option<Node> {
        let mut out: *const CFArray = std::ptr::null();
        let vals: CFRetained<CFArray<CFType>> = unsafe {
            if self.0.copy_multiple_attribute_values(names(), AXCopyMultipleAttributeOptions(0), NonNull::from(&mut out)) != AXError::Success {
                return None;
            }
            CFRetained::from_raw(NonNull::new(out.cast_mut())?.cast())
        };
        let v = vals.to_vec();
        let s = |i: usize| v.get(i).and_then(|x| string(x)).unwrap_or_default();
        let b = |i: usize| v.get(i).and_then(|x| boolean(x));
        let rect = v.get(6).and_then(|x| point(x)).zip(v.get(7).and_then(|x| point(x))).map(|((x, y), (w, h))| Rect { x, y, w, h });
        Some(Node {
            role: s(0),
            sub: s(1),
            title: s(2),
            desc: s(3),
            value: v.get(4).cloned(),
            enabled: b(5).unwrap_or(true),
            rect,
            selected: b(8).unwrap_or(false),
            focused: b(9).unwrap_or(false),
            placeholder: s(10),
        })
    }

    pub fn rect(&self) -> Option<Rect> {
        let (x, y) = point(&*self.get("AXPosition")?)?;
        let (w, h) = point(&*self.get("AXSize")?)?;
        Some(Rect { x, y, w, h })
    }
}

fn tidy(s: &str) -> String {
    // Marcas invisibles de dirección y espacios repetidos: ruido para el modelo.
    let s: String = s.chars().filter(|c| !matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '\u{feff}' | '\u{fffc}')).collect();
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

impl Node {
    fn text(&self) -> String {
        let v = self.value.as_ref().and_then(|v| string(v)).unwrap_or_default();
        for s in [&self.title, &v, &self.desc] {
            let t = tidy(s);
            if !t.is_empty() {
                return t;
            }
        }
        String::new()
    }
    fn name(&self) -> String {
        for s in [&self.title, &self.desc, &self.placeholder] {
            let t = tidy(s);
            if !t.is_empty() {
                return t;
            }
        }
        String::new()
    }
    fn role(&self) -> Option<Role> {
        Some(match (self.role.as_str(), self.sub.as_str()) {
            (_, "AXSecureTextField") => Role::Password,
            // Cerrar, minimizar y agrandar: están en todas las ventanas y casi nunca son el pedido.
            (_, "AXCloseButton" | "AXMinimizeButton" | "AXZoomButton" | "AXFullScreenButton") => return None,
            ("AXRadioButton", "AXTabButton") => Role::Tab,
            ("AXButton" | "AXDisclosureTriangle", _) => Role::Button,
            ("AXPopUpButton" | "AXMenuButton", _) => Role::Popup,
            ("AXCheckBox" | "AXRadioButton" | "AXSwitch", _) => Role::Checkbox,
            ("AXTextField" | "AXComboBox" | "AXSearchField", _) => Role::Field,
            ("AXTextArea", _) => Role::Textarea,
            ("AXLink", _) => Role::Link,
            ("AXRow", _) => Role::Row,
            ("AXMenuItem", _) => Role::Menu,
            ("AXSlider", _) => Role::Slider,
            ("AXStaticText", _) => Role::Text,
            ("AXHeading", _) => Role::Heading,
            ("AXImage", _) => Role::Image,
            _ => return None,
        })
    }
}

pub struct Found {
    pub e: Element,
    pub ax: Ax,
    score: i32,
}

/// Recorrido de una ventana con límites de tiempo y de tamaño.
pub struct Walk {
    pub found: Vec<Found>,
    pub web: Option<Ax>,
    pub url: Option<String>,
    pub scroll: Option<(Ax, f64)>,
    pub truncated: bool,
    pub visited: u32,
    menu: bool,
    finder: bool,
    words: Vec<String>,
    until: Instant,
    /// Descripciones de íconos: valen como nombre solo si no hay texto.
    pics: Vec<String>,
}

const MAX_NODES: u32 = 2500;
const MAX_ELEMENTS: usize = 70;
const MAX_TEXTS: usize = 24;

impl Walk {
    pub fn new(hint: &str, bundle: &str, cap: Duration) -> Walk {
        let words = normalize(hint).split(|c: char| !c.is_alphanumeric()).filter(|w| w.chars().count() > 2).map(str::to_string).collect();
        Walk { found: vec![], web: None, url: None, scroll: None, truncated: false, visited: 0, menu: false, finder: bundle == "com.apple.finder", words, until: Instant::now() + cap, pics: vec![] }
    }

    fn spent(&mut self) -> bool {
        self.visited += 1;
        let s = self.visited > MAX_NODES || Instant::now() > self.until;
        self.truncated |= s;
        s
    }

    /// Junta el texto de adentro: filas y botones casi nunca traen nombre propio.
    fn inner(&mut self, ax: &Ax, depth: u8, out: &mut Vec<String>, field: &mut bool) {
        if depth == 0 || out.len() >= 5 {
            return;
        }
        for c in ax.list("AXChildren", 12) {
            if out.len() >= 5 || self.spent() {
                return;
            }
            let Some(n) = c.node() else { continue };
            if n.sub == "AXSecureTextField" {
                continue;
            }
            *field |= n.role == "AXTextField";
            let t = n.text();
            if n.role == "AXImage" {
                self.pics.extend(Some(t).filter(|t| !t.is_empty()));
            } else if matches!(n.role.as_str(), "AXStaticText" | "AXTextField" | "AXTextArea" | "AXButton" | "AXHeading" | "AXLink") && !t.is_empty() {
                if !out.contains(&t) {
                    out.push(clip(&t, 80));
                }
            } else {
                self.inner(&c, depth - 1, out, field);
            }
        }
    }

    fn push(&mut self, role: Role, name: String, value: Option<String>, n: &Node, rect: Rect, selected: bool, ax: &Ax) {
        let norm = normalize(&name);
        let hits = self.words.iter().filter(|w| norm.split(|c: char| !c.is_alphanumeric()).any(|x| x == w.as_str())).count() as i32;
        let base = match role {
            Role::Menu => 60,
            Role::Field | Role::Textarea | Role::Password => 30,
            Role::Heading => 12,
            Role::Text => 4,
            Role::Image => 2,
            _ => 20,
        };
        let score = base + hits.min(4) * 25 + if n.focused { 50 } else { 0 } + if selected { 6 } else { 0 };
        self.found.push(Found { e: Element { n: 0, at: 0, role, name: clip(&name, 90), value, rect, selected, focused: n.focused, disabled: !n.enabled }, ax: ax.clone(), score });
    }

    pub fn visit(&mut self, ax: &Ax, clip_to: Rect, depth: u8) {
        if depth > 40 || self.spent() {
            return;
        }
        let Some(n) = ax.node() else { return };
        let seen = n.rect.map(|r| r.intersect(&clip_to));
        // Lo que quedó fuera de la vista no se lista: ni se ve ni se puede tocar.
        if let (Some(r), Some(v)) = (n.rect, seen)
            && r.w > 0.0
            && r.h > 0.0
            && v.is_empty()
        {
            return;
        }
        let area = seen.filter(|r| !r.is_empty()).unwrap_or(clip_to);
        let role = n.role();
        let Some(role) = role else {
            return self.container(ax, &n, area, depth);
        };
        if role == Role::Image && self.finder && !n.text().is_empty() {
            return self.push(Role::File, n.text(), None, &n, area, n.selected, ax);
        }
        let Some(rect) = seen.filter(|r| !r.is_empty()) else { return };
        let mut name = if role == Role::Text || role == Role::Heading { n.text() } else { n.name() };
        let on = n.value.as_ref().and_then(|v| boolean(v)).unwrap_or(false);
        let (mut value, mut selected, mut role) = (None, n.selected, role);
        match role {
            Role::Row => {
                let (mut parts, mut field) = (vec![], false);
                self.pics.clear();
                self.inner(ax, 4, &mut parts, &mut field);
                if parts.is_empty() {
                    parts.extend(self.pics.pop());
                }
                if parts.is_empty() {
                    return;
                }
                name = parts.join(" · ");
                if self.finder && field {
                    role = Role::File;
                    name = parts.swap_remove(0);
                }
            }
            Role::Field | Role::Textarea => {
                let v = n.value.as_ref().and_then(|v| string(v)).map(|s| tidy(&s)).unwrap_or_default();
                value = Some(clip(&v, if role == Role::Textarea { LONG } else { 160 }));
                if name.is_empty() {
                    name = ax.child("AXTitleUIElement").and_then(|t| t.node()).map(|t| t.text()).unwrap_or_default();
                }
            }
            Role::Popup => {
                value = n.value.as_ref().and_then(|v| string(v)).map(|v| clip(&tidy(&v), 60));
                // Con el menú abierto, las opciones cuelgan del botón.
                for c in ax.list("AXChildren", 4) {
                    self.visit(&c, Rect { x: -1e5, y: -1e5, w: 2e5, h: 2e5 }, depth + 1);
                }
            }
            Role::Checkbox | Role::Tab => selected |= on,
            Role::Slider => value = n.value.as_ref().and_then(|v| v.downcast_ref::<CFNumber>().and_then(|n| n.as_f64())).map(|v| format!("{v:.0}")),
            Role::Password => value = None,
            _ => {}
        }
        if name.is_empty() && !matches!(role, Role::Text | Role::Image | Role::Field | Role::Textarea | Role::Password | Role::Slider) {
            let mut parts = vec![];
            self.pics.clear();
            self.inner(ax, 3, &mut parts, &mut false);
            if parts.is_empty() {
                parts.extend(self.pics.pop());
            }
            name = parts.join(" ");
            if name.is_empty() {
                name = ax.string("AXHelp").map(|h| tidy(&h)).unwrap_or_default();
            }
        }
        if role == Role::Text && name.chars().count() < 2 {
            return;
        }
        if name.is_empty() && !matches!(role, Role::Field | Role::Textarea | Role::Password | Role::Slider) {
            return;
        }
        if role == Role::Menu {
            self.menu = true;
        }
        self.push(role, name, value, &n, rect, selected, ax);
    }

    /// El campo donde está el cursor de texto, si el recorrido no lo encontró.
    pub fn focus(&mut self, ax: &Ax) {
        if self.found.iter().any(|f| f.e.focused && f.e.role.editable()) {
            return;
        }
        let Some(n) = ax.node() else { return };
        let Some(role) = n.role().filter(|r| matches!(r, Role::Field | Role::Textarea)) else { return };
        let Some(rect) = n.rect.filter(|r| !r.is_empty()) else { return };
        let v = n.value.as_ref().and_then(|v| string(v)).map(|s| tidy(&s)).unwrap_or_default();
        let name = Some(n.name()).filter(|s| !s.is_empty()).unwrap_or_else(|| "text being edited".into());
        self.push(role, name, Some(clip(&v, 160)), &n, rect, false, ax);
        if let Some(f) = self.found.last_mut() {
            f.e.focused = true;
        }
    }

    fn container(&mut self, ax: &Ax, n: &Node, area: Rect, depth: u8) {
        match n.role.as_str() {
            "AXWebArea" => {
                if self.web.is_none() {
                    self.url = ax.url("AXURL");
                    self.web = Some(ax.clone());
                }
            }
            "AXScrollArea" => {
                let size = area.w * area.h;
                if self.scroll.as_ref().is_none_or(|(_, s)| size > *s) {
                    self.scroll = Some((ax.clone(), size));
                }
            }
            "AXScrollBar" | "AXSplitter" | "AXGrowArea" | "AXRuler" | "AXValueIndicator" | "AXColumn" | "AXMenuBar" | "AXBusyIndicator" => return,
            _ => {}
        }
        let kids = match n.role.as_str() {
            "AXTable" | "AXOutline" | "AXBrowser" | "AXList" | "AXGrid" => {
                let rows = ax.list("AXVisibleRows", 80);
                let rows = if rows.is_empty() { ax.list("AXVisibleChildren", 120) } else { rows };
                if rows.is_empty() { ax.list("AXChildren", 150) } else { rows }
            }
            _ => ax.list("AXChildren", 400),
        };
        for k in &kids {
            if Instant::now() > self.until {
                self.truncated = true;
                return;
            }
            self.visit(k, area, depth + 1);
        }
    }

    /// Se queda con lo más útil para el pedido, en el orden en que aparece, y lo numera.
    pub fn finish(&mut self) -> Vec<(Element, Ax)> {
        let mut all = std::mem::take(&mut self.found);
        if self.menu {
            // Un menú abierto tapa todo lo demás.
            all.retain(|f| f.e.role == Role::Menu);
        }
        let mut seen: Vec<(Role, String, i64, i64)> = vec![];
        all.retain(|f| {
            let k = (f.e.role, f.e.name.clone(), (f.e.rect.x / 4.0) as i64, (f.e.rect.y / 4.0) as i64);
            let new = !seen.contains(&k);
            if new {
                seen.push(k);
            }
            new
        });
        let mut order: Vec<usize> = (0..all.len()).collect();
        order.sort_by_key(|&i| (-all[i].score, i));
        let (mut keep, mut texts) = (vec![], 0);
        for i in order {
            let text = matches!(all[i].e.role, Role::Text | Role::Image | Role::Heading);
            if keep.len() >= MAX_ELEMENTS || (text && texts >= MAX_TEXTS) {
                self.truncated = true;
                continue;
            }
            texts += text as usize;
            keep.push(i);
        }
        keep.sort_unstable();
        let mut out = vec![];
        let mut all: Vec<Option<Found>> = all.into_iter().map(Some).collect();
        for (n, i) in keep.into_iter().enumerate() {
            let mut f = all[i].take().expect("índice único");
            f.e.n = n as u32 + 1;
            out.push((f.e, f.ax));
        }
        out
    }
}

/// Hasta dónde se guarda un texto largo.
const LONG: usize = 400;

/// Contenido de un área de texto, igual a como sale en la lectura de la ventana.
pub fn long_text(e: &Ax) -> Option<String> {
    (e.string("AXRole").as_deref() == Some("AXTextArea")).then(|| clip(&tidy(&e.string("AXValue").unwrap_or_default()), LONG))
}
