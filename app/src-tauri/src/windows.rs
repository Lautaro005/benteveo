//! Configuración y la bienvenida: ventanas comunes, que existen solo mientras se usan.

use crate::session::{self, State};
use tauri::{ActivationPolicy, AppHandle, LogicalPosition, Manager, TitleBarStyle, WebviewUrl, WebviewWindowBuilder, WindowEvent, utils::config::Color};

const COMMON: [&str; 2] = ["settings", "welcome"];

pub fn open(app: &AppHandle, label: &'static str, section: &str) {
    let (app, section) = (app.clone(), section.to_string());
    let _ = app.clone().run_on_main_thread(move || {
        session::close(&app);
        let _ = app.set_activation_policy(ActivationPolicy::Regular);
        if let Some(w) = app.get_webview_window(label) {
            if !section.is_empty() {
                use tauri::Emitter;
                let _ = app.emit("section", section);
            }
            let _ = w.show();
            let _ = w.set_focus();
            return;
        }
        // En la bienvenida, el aviso de quién recibe los datos tiene que verse entero.
        let (w, h, low) = if label == "welcome" { (720.0, 600.0, 560.0) } else { (800.0, 600.0, 440.0) };
        let made = WebviewWindowBuilder::new(&app, label, WebviewUrl::App(format!("{label}.html#{section}").into()))
            .title("Benteveo")
            .inner_size(w, h)
            .min_inner_size(640.0, low)
            .title_bar_style(TitleBarStyle::Overlay)
            .hidden_title(true)
            .traffic_light_position(LogicalPosition::new(20.0, 24.0))
            .accept_first_mouse(true)
            // El antifaz es el mismo color en claro y en oscuro: así no hay un destello blanco al abrir.
            .background_color(Color(21, 22, 21, 255))
            .center()
            .build();
        match made {
            Ok(w) => {
                let a = app.clone();
                w.on_window_event(move |e| {
                    if matches!(e, WindowEvent::Destroyed) {
                        gone(&a, label);
                    }
                });
                let _ = w.set_focus();
            }
            Err(e) => session::log(serde_json::json!({"kind": "window", "error": e.to_string()})),
        }
    });
}

/// Sin ventanas abiertas, Benteveo vuelve a ser solo la barra.
fn gone(app: &AppHandle, label: &str) {
    if !COMMON.iter().any(|l| *l != label && app.get_webview_window(l).is_some()) {
        let _ = app.set_activation_policy(ActivationPolicy::Accessory);
    }
}

pub fn theme(app: &AppHandle) {
    use crate::prefs::Theme;
    let s: State = app.state();
    let t = s.prefs.read().unwrap().theme;
    app.set_theme(match t {
        Theme::System => None,
        Theme::Light => Some(tauri::Theme::Light),
        Theme::Dark => Some(tauri::Theme::Dark),
    });
}
