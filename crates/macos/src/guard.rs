//! Guarda de entrada: nota enseguida cuando el usuario mueve el mouse o escribe.

use crate::input::MARK;
use objc2_core_foundation::{CFMachPort, CFRetained, CFRunLoop, kCFRunLoopCommonModes};
use objc2_core_graphics::{CGEvent, CGEventField, CGEventTapLocation, CGEventTapOptions, CGEventTapPlacement, CGEventTapProxy, CGEventType};
use std::{
    ffi::c_void,
    ptr::NonNull,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum UserInput {
    /// Movió el mouse más que un temblor de la mano.
    Move,
    Click {
        x: f64,
        y: f64,
    },
    Scroll,
    Key,
    Escape,
    /// Escape dos veces seguidas: frenar.
    EscapeTwice,
}

type Callback = Box<dyn Fn(UserInput) + Send + Sync>;

struct State {
    cb: Callback,
    moved: Mutex<(f64, Instant)>,
    esc: Mutex<Option<Instant>>,
    port: Mutex<Option<Port>>,
}
struct Port(CFRetained<CFMachPort>);
struct Loop(CFRetained<CFRunLoop>);
// SAFETY: habilitar un puerto y parar un bucle se puede hacer desde cualquier hilo.
unsafe impl Send for Port {}
unsafe impl Send for Loop {}

/// Puntos de movimiento seguidos que cuentan como «lo movió».
const TREMOR: f64 = 12.0;

pub struct Guard {
    state: Arc<State>,
    looper: Loop,
    on: AtomicBool,
}
unsafe impl Sync for Guard {}

unsafe extern "C-unwind" fn tap(_: CGEventTapProxy, kind: CGEventType, event: NonNull<CGEvent>, info: *mut c_void) -> *mut CGEvent {
    // SAFETY: `info` es el estado, vivo mientras corre el bucle.
    let (st, e) = unsafe { (&*(info as *const State), event.as_ref()) };
    if kind == CGEventType::TapDisabledByTimeout || kind == CGEventType::TapDisabledByUserInput {
        if let Some(p) = &*st.port.lock().unwrap() {
            CGEvent::tap_enable(&p.0, true);
        }
        return event.as_ptr();
    }
    let field = |f| CGEvent::integer_value_field(Some(e), f);
    if field(CGEventField::EventSourceUserData) == MARK {
        return event.as_ptr();
    }
    let what = match kind {
        CGEventType::MouseMoved | CGEventType::LeftMouseDragged | CGEventType::RightMouseDragged => {
            let d = (field(CGEventField::MouseEventDeltaX) as f64).hypot(field(CGEventField::MouseEventDeltaY) as f64);
            let mut m = st.moved.lock().unwrap();
            if m.1.elapsed() > Duration::from_millis(250) {
                m.0 = 0.0;
            }
            *m = (m.0 + d, Instant::now());
            (m.0 >= TREMOR).then(|| {
                m.0 = 0.0;
                UserInput::Move
            })
        }
        CGEventType::KeyDown if field(CGEventField::KeyboardEventKeycode) == 53 => {
            let mut last = st.esc.lock().unwrap();
            let twice = last.is_some_and(|t| t.elapsed() < Duration::from_millis(500));
            *last = (!twice).then(Instant::now);
            Some(if twice { UserInput::EscapeTwice } else { UserInput::Escape })
        }
        CGEventType::KeyDown => Some(UserInput::Key),
        CGEventType::ScrollWheel => Some(UserInput::Scroll),
        CGEventType::LeftMouseDown | CGEventType::RightMouseDown | CGEventType::OtherMouseDown => {
            let p = CGEvent::location(Some(e));
            Some(UserInput::Click { x: p.x, y: p.y })
        }
        _ => None,
    };
    if let Some(w) = what {
        (st.cb)(w);
    }
    event.as_ptr()
}

impl Guard {
    /// Necesita el permiso de Accesibilidad. Nace apagada.
    pub fn start(cb: impl Fn(UserInput) + Send + Sync + 'static) -> Option<Guard> {
        let state = Arc::new(State { cb: Box::new(cb), moved: Mutex::new((0.0, Instant::now())), esc: Mutex::new(None), port: Mutex::new(None) });
        let (tx, rx) = mpsc::channel::<Option<Loop>>();
        let st = state.clone();
        std::thread::Builder::new()
            .name("benteveo-guarda".into())
            .spawn(move || {
                let kinds = [
                    CGEventType::MouseMoved,
                    CGEventType::LeftMouseDragged,
                    CGEventType::RightMouseDragged,
                    CGEventType::LeftMouseDown,
                    CGEventType::RightMouseDown,
                    CGEventType::OtherMouseDown,
                    CGEventType::KeyDown,
                    CGEventType::ScrollWheel,
                ];
                let mask = kinds.iter().fold(0u64, |m, k| m | 1 << k.0);
                // SAFETY: `st` vive en este hilo hasta que termina el bucle.
                let port = unsafe {
                    CGEvent::tap_create(CGEventTapLocation::SessionEventTap, CGEventTapPlacement::HeadInsertEventTap, CGEventTapOptions::Default, mask, Some(tap), Arc::as_ptr(&st) as *mut c_void)
                };
                let (Some(port), Some(rl)) = (port, CFRunLoop::current()) else {
                    let _ = tx.send(None);
                    return;
                };
                let src = CFMachPort::new_run_loop_source(None, Some(&port), 0);
                rl.add_source(src.as_deref(), unsafe { kCFRunLoopCommonModes });
                CGEvent::tap_enable(&port, false);
                *st.port.lock().unwrap() = Some(Port(port));
                let _ = tx.send(Some(Loop(rl)));
                CFRunLoop::run();
                drop(st);
            })
            .ok()?;
        let looper = rx.recv().ok()??;
        Some(Guard { state, looper, on: AtomicBool::new(false) })
    }

    /// Solo escucha durante una sesión.
    pub fn enable(&self, on: bool) {
        if self.on.swap(on, Ordering::AcqRel) == on {
            return;
        }
        *self.state.moved.lock().unwrap() = (0.0, Instant::now());
        *self.state.esc.lock().unwrap() = None;
        if let Some(p) = &*self.state.port.lock().unwrap() {
            CGEvent::tap_enable(&p.0, on);
        }
    }
}

impl Drop for Guard {
    fn drop(&mut self) {
        self.enable(false);
        self.looper.0.stop();
    }
}
