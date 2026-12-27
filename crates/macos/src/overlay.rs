//! El cursor de Benteveo: una capa transparente que no recibe clics, no toma el foco y no entra
//! en la captura propia. Solo hilo principal.
//!
//! Todo se dibuja en el sistema de AppKit, con el origen abajo a la izquierda: la conversión se hace
//! una sola vez, en `Pane::up`. Pedirle a la capa que invierta el eje no sirve, AppKit lo pisa.

use benteveo_core::types::Rect;
use objc2::{MainThreadMarker, MainThreadOnly, rc::Retained, runtime::AnyObject};
use objc2_app_kit::{
    NSAccessibility, NSBackingStoreType, NSColor, NSFont, NSFontAttributeName, NSFontWeightMedium, NSScreen, NSScreenSaverWindowLevel, NSStringDrawing, NSView, NSWindow, NSWindowCollectionBehavior,
    NSWindowSharingType, NSWindowStyleMask, NSWorkspace,
};
use objc2_core_foundation::{CFRetained, CGAffineTransform, CGFloat, CGPoint, CGRect, CGSize};
use objc2_core_graphics::{CGColor, CGMutablePath, CGPath};
use objc2_foundation::{NSArray, NSDictionary, NSNumber, NSString, NSValue, ns_string};
use objc2_quartz_core::{CABasicAnimation, CAGradientLayer, CALayer, CAMediaTiming, CAMediaTimingFunction, CAShapeLayer, CATextLayer, CATransaction};
use std::cell::{Cell, RefCell};

struct Pane {
    window: Retained<NSWindow>,
    /// En coordenadas de pantalla con origen arriba a la izquierda.
    frame: Rect,
    cursor: Retained<CALayer>,
    pill: Retained<CALayer>,
    text: Retained<CATextLayer>,
    ring: Retained<CAShapeLayer>,
}

pub struct Overlay {
    panes: RefCell<Vec<Pane>>,
    at: Cell<(f64, f64)>,
    shown: Cell<bool>,
    /// Agrandado y con etiqueta, según las preferencias.
    look: Cell<(f64, bool)>,
    mtm: MainThreadMarker,
}

impl Pane {
    /// De pantalla (origen arriba) a la capa (origen abajo).
    fn up(&self, x: f64, y: f64) -> CGPoint {
        CGPoint { x: x - self.frame.x, y: self.frame.h - (y - self.frame.y) }
    }
}

/// Alto de la etiqueta.
const PILL: f64 = 24.0;

/// Los de `DESIGN.md`: el pecho, el antifaz y la ceja.
const LIGHT: (f64, f64, f64) = (1.0, 0.851, 0.294);
const YELLOW: (f64, f64, f64) = (0.984, 0.796, 0.094);
const DARK: (f64, f64, f64) = (0.082, 0.086, 0.082);
const WHITE: (f64, f64, f64) = (0.988, 0.988, 0.984);

fn color((r, g, b): (f64, f64, f64), a: f64) -> CFRetained<CGColor> {
    CGColor::new_srgb(r, g, b, a)
}

/// Flecha de puntas redondeadas. La punta queda en el origen y el cuerpo baja hacia la derecha.
fn arrow() -> CFRetained<CGMutablePath> {
    // Vértice y radio, con «y» hacia abajo.
    const P: [(f64, f64, f64); 4] = [(0.0, 0.0, 1.8), (8.0, 28.0, 3.0), (13.6, 16.8, 2.0), (26.0, 11.8, 3.0)];
    let p = CGMutablePath::new();
    let none = std::ptr::null::<CGAffineTransform>();
    let (a, b) = (P[3], P[0]);
    // SAFETY: la transformación nula significa «ninguna».
    unsafe {
        CGMutablePath::move_to_point(Some(&p), none, (a.0 + b.0) / 2.0, -(a.1 + b.1) / 2.0);
        for (i, v) in P.iter().enumerate() {
            let n = P[(i + 1) % P.len()];
            let to = if i + 1 == P.len() { ((n.0 + v.0) / 2.0, (n.1 + v.1) / 2.0) } else { (n.0, n.1) };
            CGMutablePath::add_arc_to_point(Some(&p), none, v.0, -v.1, to.0, -to.1, v.2);
        }
    }
    CGMutablePath::close_subpath(Some(&p));
    p
}

fn colors(a: &CGColor, b: &CGColor) -> Retained<NSArray> {
    // SAFETY: un CGColor es un objeto de Objective-C válido.
    let any = |c: &CGColor| unsafe { &*(c as *const CGColor).cast::<AnyObject>() };
    NSArray::from_slice(&[any(a), any(b)])
}

/// Cambia propiedades sin la animación automática de Core Animation.
fn now(f: impl FnOnce()) {
    CATransaction::begin();
    CATransaction::setDisableActions(true);
    f();
    CATransaction::commit();
}

impl Overlay {
    pub fn new(mtm: MainThreadMarker) -> Overlay {
        let o = Overlay { panes: RefCell::default(), at: Cell::new((0.0, 0.0)), shown: Cell::new(false), look: Cell::new((1.0, true)), mtm };
        o.rebuild();
        o
    }

    fn rebuild(&self) {
        for p in self.panes.borrow_mut().drain(..) {
            p.window.orderOut(None);
        }
        let screens = NSScreen::screens(self.mtm);
        let Some(main) = screens.firstObject() else { return };
        let top = main.frame().size.height;
        *self.panes.borrow_mut() = screens.iter().map(|s| self.pane(&s, top)).collect();
    }

    fn pane(&self, screen: &NSScreen, top: f64) -> Pane {
        let f = screen.frame();
        // SAFETY: inicializador designado de NSWindow; la ventana queda en manos de Rust.
        let w = unsafe {
            let w = NSWindow::initWithContentRect_styleMask_backing_defer(NSWindow::alloc(self.mtm), f, NSWindowStyleMask::Borderless, NSBackingStoreType::Buffered, false);
            w.setReleasedWhenClosed(false);
            w
        };
        w.setOpaque(false);
        w.setBackgroundColor(Some(&NSColor::clearColor()));
        w.setHasShadow(false);
        w.setIgnoresMouseEvents(true);
        w.setLevel(NSScreenSaverWindowLevel);
        w.setSharingType(NSWindowSharingType::None);
        w.setHidesOnDeactivate(false);
        w.setCollectionBehavior(
            NSWindowCollectionBehavior::CanJoinAllSpaces | NSWindowCollectionBehavior::Stationary | NSWindowCollectionBehavior::FullScreenAuxiliary | NSWindowCollectionBehavior::IgnoresCycle,
        );
        // La capa no es para lectores de pantalla ni para la propia lectura.
        w.setAccessibilityElement(false);
        let view = NSView::new(self.mtm);
        let root = CALayer::new();
        view.setLayer(Some(&root));
        view.setWantsLayer(true);
        w.setContentView(Some(&view));
        let scale = screen.backingScaleFactor();

        let ring = CAShapeLayer::new();
        ring.setFillColor(Some(&color(YELLOW, 0.14)));
        ring.setStrokeColor(Some(&color(YELLOW, 1.0)));
        ring.setLineWidth(2.5);
        ring.setHidden(true);

        let cursor = CALayer::new();
        cursor.setAnchorPoint(CGPoint { x: 0.0, y: 0.0 });
        // Borde blanco, un filo oscuro y sombra: se distingue sobre fondos claros y oscuros.
        let rim = CAShapeLayer::new();
        rim.setPath(Some(&arrow()));
        rim.setFillColor(None);
        rim.setStrokeColor(Some(&color(DARK, 0.34)));
        rim.setLineWidth(5.4);
        rim.setLineJoin(ns_string!("round"));
        rim.setContentsScale(scale);
        let edge = CAShapeLayer::new();
        edge.setPath(Some(&arrow()));
        edge.setFillColor(Some(&color(WHITE, 1.0)));
        edge.setStrokeColor(Some(&color(WHITE, 1.0)));
        edge.setLineWidth(4.2);
        edge.setLineJoin(ns_string!("round"));
        edge.setContentsScale(scale);
        edge.setShadowColor(Some(&color(DARK, 1.0)));
        edge.setShadowOpacity(0.45);
        edge.setShadowRadius(3.4);
        edge.setShadowOffset(CGSize { width: 0.0, height: -2.0 });
        let body = CAGradientLayer::new();
        body.setFrame(rect(0.0, -30.0, 30.0, 30.0));
        let (from, to) = (color(LIGHT, 1.0), color(YELLOW, 1.0));
        // SAFETY: la capa espera colores de Core Graphics.
        unsafe { body.setColors(Some(&colors(&from, &to))) };
        body.setStartPoint(CGPoint { x: 0.1, y: 1.0 });
        body.setEndPoint(CGPoint { x: 0.6, y: 0.1 });
        let mask = CAShapeLayer::new();
        mask.setPath(Some(&arrow()));
        mask.setContentsScale(scale);
        mask.setFrame(rect(0.0, 30.0, 30.0, 30.0));
        // SAFETY: la máscara es una capa nueva, sin otro padre.
        unsafe { body.setMask(Some(&mask)) };
        cursor.addSublayer(&rim);
        cursor.addSublayer(&edge);
        cursor.addSublayer(&body);

        let pill = CALayer::new();
        pill.setBackgroundColor(Some(&color(DARK, 1.0)));
        pill.setCornerRadius(9.0);
        pill.setBorderWidth(0.5);
        pill.setBorderColor(Some(&color(WHITE, 0.22)));
        pill.setShadowColor(Some(&color(DARK, 1.0)));
        pill.setShadowOpacity(0.25);
        pill.setShadowRadius(4.0);
        pill.setShadowOffset(CGSize { width: 0.0, height: -1.5 });
        let text = CATextLayer::new();
        text.setContentsScale(scale);
        text.setFontSize(12.0);
        text.setForegroundColor(Some(&color((1.0, 1.0, 1.0), 1.0)));
        // SAFETY: CATextLayer acepta un NSFont como fuente.
        unsafe { text.setFont(Some(&*(Retained::as_ptr(&NSFont::systemFontOfSize_weight(12.0, NSFontWeightMedium)).cast::<objc2_core_foundation::CFType>()))) };
        pill.addSublayer(&text);
        cursor.addSublayer(&pill);
        cursor.setHidden(true);
        root.addSublayer(&ring);
        root.addSublayer(&cursor);
        Pane { window: w, frame: Rect { x: f.origin.x, y: top - f.origin.y - f.size.height, w: f.size.width, h: f.size.height }, cursor, pill, text, ring }
    }

    /// Aparece donde está el puntero del usuario.
    pub fn show(&self, x: f64, y: f64, label: &str) {
        let screens = NSScreen::screens(self.mtm);
        if screens.len() != self.panes.borrow().len() {
            self.rebuild();
            let l = self.look.get();
            self.look(l.0 > 1.0, l.1);
        }
        self.at.set((x + 14.0, y + 14.0));
        self.shown.set(true);
        now(|| {
            for p in self.panes.borrow().iter() {
                let here = inside(&p.frame, x, y);
                p.ring.setHidden(true);
                p.cursor.removeAllAnimations();
                p.cursor.setHidden(!here);
                p.cursor.setPosition(p.up(x + 14.0, y + 14.0));
                self.write(p, label, (x + 14.0, y + 14.0));
                p.window.orderFrontRegardless();
            }
        });
        CATransaction::flush();
    }

    fn write(&self, p: &Pane, label: &str, (x, y): (f64, f64)) {
        let s = NSString::from_str(label);
        let font = NSFont::systemFontOfSize_weight(12.0, unsafe { NSFontWeightMedium });
        // SAFETY: la clave de fuente lleva una NSFont.
        let size = unsafe { s.sizeWithAttributes(Some(&NSDictionary::from_slices(&[NSFontAttributeName], &[font.as_ref()]))) };
        let w = size.width.ceil() + 1.0;
        // SAFETY: CATextLayer acepta una cadena.
        unsafe { p.text.setString(Some(&s)) };
        p.text.setFrame(rect(11.0, 4.5, w, 15.0));
        let wide = w + 22.0;
        // Cerca del borde derecho o del de abajo, la etiqueta va del otro lado.
        let left = x - p.frame.x + wide + 30.0 > p.frame.w;
        let above = y - p.frame.y + PILL + 32.0 > p.frame.h;
        p.pill.setFrame(rect(if left { -wide - 6.0 } else { 20.0 }, if above { 6.0 } else { -21.0 - PILL }, wide, PILL));
        p.pill.setHidden(label.is_empty() || !self.look.get().1);
    }

    pub fn look(&self, big: bool, label: bool) {
        self.look.set((if big { 1.5 } else { 1.0 }, label));
        let k = self.look.get().0;
        // La punta está en el origen de la capa: al agrandarla no se corre de lo que señala.
        now(|| self.panes.borrow().iter().for_each(|p| p.cursor.setAffineTransform(CGAffineTransform { a: k, b: 0.0, c: 0.0, d: k, tx: 0.0, ty: 0.0 })));
    }

    pub fn label(&self, label: &str) {
        now(|| self.panes.borrow().iter().for_each(|p| self.write(p, label, self.at.get())));
    }

    /// Va hasta un elemento. Sale ya mismo aunque el paso todavía se esté escribiendo.
    pub fn go(&self, to: Rect, label: &str) {
        let (x, y) = to.center();
        let (x, y) = (x.min(to.x + to.w - 4.0).max(to.x), y);
        let from = self.at.replace((x, y));
        let far = (x - from.0).hypot(y - from.1);
        let still = NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion();
        for p in self.panes.borrow().iter() {
            let here = inside(&p.frame, x, y);
            let end = p.up(x, y);
            let start = unsafe { p.cursor.presentationLayer() }.filter(|_| !p.cursor.isHidden()).map(|l| l.position());
            now(|| {
                self.write(p, label, (x, y));
                p.cursor.setHidden(!here);
                p.cursor.setPosition(end);
            });
            if let (Some(s), true, false) = (start, here, still) {
                let a = CABasicAnimation::animationWithKeyPath(Some(ns_string!("position")));
                // SAFETY: «position» lleva un punto.
                unsafe { a.setFromValue(Some(&NSValue::valueWithPoint(s))) };
                a.setDuration((0.12 + far / 6000.0).min(0.26));
                a.setTimingFunction(Some(&CAMediaTimingFunction::functionWithControlPoints(0.22, 0.9, 0.3, 1.0)));
                p.cursor.addAnimation_forKey(&a, Some(ns_string!("go")));
            }
        }
        CATransaction::flush();
    }

    /// Marca dónde tocar, en el modo enseñar.
    pub fn mark(&self, at: Rect, label: &str) {
        self.go(at, label);
        for p in self.panes.borrow().iter() {
            let (x, y) = at.center();
            let here = inside(&p.frame, x, y);
            now(|| {
                p.ring.setHidden(!here);
                let low = p.up(at.x - 4.0, at.y + at.h + 4.0);
                let r = rect(low.x, low.y, at.w + 8.0, at.h + 8.0);
                let c = 8.0f64.min(r.size.height / 2.0);
                // SAFETY: sin transformación.
                let path = unsafe { CGPath::with_rounded_rect(r, c, c, std::ptr::null()) };
                p.ring.setPath(Some(&path));
            });
            if here {
                let a = CABasicAnimation::animationWithKeyPath(Some(ns_string!("opacity")));
                // SAFETY: «opacity» lleva números.
                unsafe {
                    a.setFromValue(Some(&NSNumber::new_f64(1.0)));
                    a.setToValue(Some(&NSNumber::new_f64(0.45)));
                }
                a.setDuration(0.7);
                a.setAutoreverses(true);
                a.setRepeatCount(f32::MAX);
                p.ring.addAnimation_forKey(&a, Some(ns_string!("pulse")));
            }
        }
        CATransaction::flush();
    }

    pub fn unmark(&self) {
        now(|| self.panes.borrow().iter().for_each(|p| p.ring.setHidden(true)));
    }

    pub fn hide(&self) {
        if !self.shown.replace(false) {
            return;
        }
        now(|| {
            for p in self.panes.borrow().iter() {
                p.cursor.setHidden(true);
                p.ring.setHidden(true);
                p.window.orderOut(None);
            }
        });
        CATransaction::flush();
    }
}

impl Overlay {
    /// El cursor no sale en las capturas, para que Benteveo no se vea a sí mismo. Las pruebas sí lo necesitan.
    pub fn show_in_captures(&self) {
        self.panes.borrow().iter().for_each(|p| p.window.setSharingType(NSWindowSharingType::ReadOnly));
    }

    /// Una franja lisa, desde `top` hasta el borde de abajo, que tapa lo que haya al filmar. Queda debajo de la barra.
    pub fn backdrop(&self, top: f64, (r, g, b): (f64, f64, f64)) -> Retained<NSWindow> {
        let p = self.panes.borrow();
        let pane = p.first().expect("hay una pantalla");
        let mut frame = pane.window.frame();
        frame.size.height = pane.up(0.0, top).y - frame.origin.y;
        // SAFETY: `releasedWhenClosed` va en falso: la ventana la maneja Rust.
        let w = unsafe {
            let w = NSWindow::initWithContentRect_styleMask_backing_defer(self.mtm.alloc(), frame, NSWindowStyleMask::Borderless, NSBackingStoreType::Buffered, false);
            w.setReleasedWhenClosed(false);
            w
        };
        w.setBackgroundColor(Some(&NSColor::colorWithSRGBRed_green_blue_alpha(r, g, b, 1.0)));
        w.setIgnoresMouseEvents(true);
        w.setLevel(objc2_app_kit::NSFloatingWindowLevel);
        w.orderFrontRegardless();
        w
    }

    /// Fondo propio, mitad claro y mitad oscuro, con una cruz en cada punto de `marks`. Sirve para mirar
    /// el cursor en una captura sin mostrar nada del usuario; solo acá la capa se deja capturar.
    pub fn rehearse(&self, at: Rect, marks: &[(f64, f64)]) -> Retained<NSWindow> {
        let p = self.panes.borrow();
        let pane = p.first().expect("hay una pantalla");
        self.show_in_captures();
        let low = pane.up(at.x, at.y + at.h);
        // SAFETY: igual que en `pane`.
        let w = unsafe {
            let w =
                NSWindow::initWithContentRect_styleMask_backing_defer(NSWindow::alloc(self.mtm), rect(low.x, low.y, at.w, at.h), NSWindowStyleMask::Borderless, NSBackingStoreType::Buffered, false);
            w.setReleasedWhenClosed(false);
            w
        };
        w.setIgnoresMouseEvents(true);
        w.setLevel(NSScreenSaverWindowLevel - 1);
        let (view, root) = (NSView::new(self.mtm), CALayer::new());
        let add = |x: f64, y: f64, w: f64, h: f64, c: (f64, f64, f64)| {
            let l = CALayer::new();
            l.setFrame(rect(x, y, w, h));
            l.setBackgroundColor(Some(&color(c, 1.0)));
            root.addSublayer(&l);
        };
        add(0.0, 0.0, at.w / 2.0, at.h, WHITE);
        add(at.w / 2.0, 0.0, at.w / 2.0, at.h, (0.13, 0.14, 0.17));
        for (x, y) in marks {
            let (x, y) = (x - at.x, at.h - (y - at.y));
            add(x - 40.0, y - 0.25, 80.0, 0.5, (0.9, 0.1, 0.2));
            add(x - 0.25, y - 40.0, 0.5, 80.0, (0.9, 0.1, 0.2));
        }
        view.setLayer(Some(&root));
        view.setWantsLayer(true);
        w.setContentView(Some(&view));
        w.orderFrontRegardless();
        w
    }
}

fn rect(x: CGFloat, y: CGFloat, w: CGFloat, h: CGFloat) -> CGRect {
    CGRect { origin: CGPoint { x, y }, size: CGSize { width: w, height: h } }
}

fn inside(r: &Rect, x: f64, y: f64) -> bool {
    x >= r.x && y >= r.y && x < r.x + r.w && y < r.y + r.h
}
