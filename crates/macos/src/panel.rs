//! La barra como panel que recibe teclado sin activar Benteveo: la app en la que estabas sigue adelante.

use benteveo_core::types::Rect;
use block2::RcBlock;
use objc2::{ClassType, MainThreadMarker, define_class, rc::Retained, runtime::AnyObject};
use objc2_app_kit::{NSEvent, NSEventMask, NSPanel, NSScreen, NSStatusWindowLevel, NSWindow, NSWindowCollectionBehavior, NSWindowStyleMask};
use std::{
    cell::{Cell, RefCell},
    ffi::c_void,
    ptr::NonNull,
};

define_class!(
    // SAFETY: solo cambia dos respuestas; no agrega variables, así la memoria del objeto es la misma.
    #[unsafe(super(NSPanel))]
    #[name = "BenteveoPanel"]
    struct BarPanel;

    impl BarPanel {
        #[unsafe(method(canBecomeKeyWindow))]
        fn can_key(&self) -> bool {
            true
        }
        #[unsafe(method(canBecomeMainWindow))]
        fn can_main(&self) -> bool {
            false
        }
    }
);

/// Manejo de la barra. Solo hilo principal.
pub struct Bar {
    window: *const NSWindow,
    outside: RefCell<Option<Retained<AnyObject>>>,
    /// Altura del borde de abajo del antifaz, y cuánto hay por debajo.
    line: Cell<(f64, f64)>,
}

unsafe extern "C" {
    fn object_setClass(obj: *mut AnyObject, cls: *const objc2::runtime::AnyClass) -> *const objc2::runtime::AnyClass;
}

impl Bar {
    /// # Safety
    /// `window` es la NSWindow de una ventana de Tauri que vive tanto como la app.
    pub unsafe fn adopt(window: *mut c_void, _mtm: MainThreadMarker) -> Bar {
        unsafe {
            object_setClass(window.cast(), BarPanel::class());
            let w = &*(window as *const NSPanel);
            w.setStyleMask(w.styleMask() | NSWindowStyleMask::NonactivatingPanel);
            w.setFloatingPanel(true);
            w.setBecomesKeyOnlyIfNeeded(false);
            w.setHidesOnDeactivate(false);
            w.setLevel(NSStatusWindowLevel);
            w.setCollectionBehavior(NSWindowCollectionBehavior::CanJoinAllSpaces | NSWindowCollectionBehavior::FullScreenAuxiliary | NSWindowCollectionBehavior::Stationary);
            w.setMovableByWindowBackground(true);
            // La sombra la dibuja el sistema con la forma de la barra: no hace falta un margen que tape clics.
            w.setHasShadow(true);
        }
        Bar { window: window as *const NSWindow, outside: RefCell::new(None), line: Cell::new((0.0, 0.0)) }
    }

    fn w(&self) -> &NSWindow {
        // SAFETY: lo garantiza `adopt`.
        unsafe { &*self.window }
    }

    pub fn show(&self) {
        self.w().orderFrontRegardless();
        self.w().makeKeyWindow();
    }

    /// Devuelve el teclado a la app de adelante, sin esconder la barra.
    pub fn yield_keyboard(&self) {
        if self.w().isKeyWindow() {
            self.w().orderOut(None);
            self.w().orderFrontRegardless();
        }
    }

    pub fn hide(&self) {
        self.listen_outside(None);
        self.w().orderOut(None);
    }

    /// Avisa cuando se toca cualquier cosa que no sea de Benteveo. Solo mientras la barra se ve; no necesita permisos.
    pub fn on_outside(&self, f: impl Fn() + 'static) {
        self.listen_outside(Some(RcBlock::new(move |_: NonNull<NSEvent>| f())));
    }

    fn listen_outside(&self, f: Option<RcBlock<dyn Fn(NonNull<NSEvent>)>>) {
        if let Some(old) = self.outside.take() {
            // SAFETY: es el objeto que devolvió AppKit al empezar a escuchar.
            unsafe { NSEvent::removeMonitor(&old) };
        }
        let clicks = NSEventMask::LeftMouseDown | NSEventMask::RightMouseDown | NSEventMask::OtherMouseDown;
        self.outside.replace(f.and_then(|f| NSEvent::addGlobalMonitorForEventsMatchingMask_handler(clicks, &f)));
    }

    pub fn visible(&self) -> bool {
        self.w().isVisible()
    }
    pub fn is_key(&self) -> bool {
        self.w().isKeyWindow()
    }
    pub fn pass_clicks(&self, on: bool) {
        self.w().setIgnoresMouseEvents(on);
    }

    /// Dónde está, con origen arriba a la izquierda.
    pub fn frame(&self, mtm: MainThreadMarker) -> Rect {
        let f = self.w().frame();
        let top = NSScreen::screens(mtm).firstObject().map_or(0.0, |s| s.frame().size.height);
        Rect { x: f.origin.x, y: top - f.origin.y - f.size.height, w: f.size.width, h: f.size.height }
    }

    /// `above` es lo que va del borde de arriba al de abajo del antifaz; `below`, el pecho. Lo de arriba
    /// crece hacia arriba y lo de abajo hacia abajo: la línea donde se escribe no se mueve nunca.
    pub fn size(&self, above: f64, below: f64) {
        let mut f = self.w().frame();
        // Si el usuario la corrió, vale el lugar nuevo.
        let line = f.origin.y + self.line.get().1;
        self.line.set((line, below));
        f.origin.y = line - below;
        f.size.height = above + below;
        self.w().setFrame_display(f, true);
        self.w().invalidateShadow();
    }

    /// La página ya se dibujó con su forma nueva: se rehace la sombra.
    pub fn reshade(&self) {
        self.w().invalidateShadow();
    }

    /// Abajo al centro de la pantalla donde está el mouse.
    pub fn place(&self, mtm: MainThreadMarker) {
        let p = NSEvent::mouseLocation();
        let s = NSScreen::screens(mtm).iter().find(|s| {
            let f = s.frame();
            p.x >= f.origin.x && p.x < f.origin.x + f.size.width && p.y >= f.origin.y && p.y < f.origin.y + f.size.height
        });
        let Some(v) = s.or_else(|| NSScreen::mainScreen(mtm)).map(|s| s.visibleFrame()) else { return };
        let mut f = self.w().frame();
        f.origin.x = v.origin.x + (v.size.width - f.size.width) / 2.0;
        // Lugar para que aparezca el pecho sin tapar el Dock.
        f.origin.y = v.origin.y + 64.0 - self.line.get().1;
        self.w().setFrame_display(f, true);
    }
}
