mod bench;
mod commands;
mod keys;
mod login;
mod mind;
mod prefs;
mod providers;
mod session;
mod tray;
mod update;
mod voice;
mod windows;

use objc2::MainThreadMarker;
use session::{Session, State, UI, Ui};
use tauri::{ActivationPolicy, Manager, RunEvent};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    // Con esto el instalador comprueba que lo que armó arranca.
    if args.get(1).is_some_and(|a| a == "--version") {
        return println!("{}", update::VERSION);
    }
    let app = tauri::Builder::default()
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, _, e| {
                    if e.state() == ShortcutState::Pressed {
                        session::toggle(app);
                        voice::pressed(app);
                    } else {
                        voice::released(app);
                    }
                })
                .build(),
        )
        .manage(Session::new())
        .invoke_handler(tauri::generate_handler![
            commands::boot,
            commands::status,
            commands::ask,
            commands::stop,
            commands::answer,
            commands::hold,
            commands::resume,
            commands::painted,
            commands::close,
            commands::size,
            commands::permission,
            commands::relaunch,
            commands::show,
            commands::set,
            commands::shortcut_pause,
            commands::provider_list,
            commands::provider,
            commands::provider_fix,
            commands::key,
            commands::key_page,
            commands::server_add,
            commands::server_remove,
            commands::model_try,
            commands::model_choose,
            commands::model_toggle,
            commands::advice,
            commands::blocked,
            commands::block,
            commands::log_read,
            commands::log_clear,
            commands::wipe,
            commands::demo,
            commands::draft,
            commands::open_site,
            mind::memory_list,
            mind::memory_write,
            mind::memory_confirm,
            mind::memory_remove,
            mind::memory_clear,
            mind::memory_export,
            voice::voice_info,
            voice::voice_sample,
            voice::voice_listen,
            voice::voice_hush,
            update::update_state,
            update::update_look,
            update::update_seen,
            update::update_start,
            update::update_restart,
            update::update_copy,
            update::update_log
        ])
        .setup(move |app| {
            app.set_activation_policy(ActivationPolicy::Accessory);
            let h = app.handle().clone();
            let mtm = MainThreadMarker::new().expect("hilo principal");
            let win = app.get_webview_window("bar").expect("la barra");
            // SAFETY: la ventana de la barra vive tanto como la app.
            let bar = unsafe { benteveo_macos::panel::Bar::adopt(win.ns_window()?, mtm) };
            let overlay = benteveo_macos::overlay::Overlay::new(mtm);
            let s: State = app.state();
            let (key, look, welcome) = {
                let p = s.prefs.read().unwrap();
                (p.shortcut.clone(), p.cursor, p.welcome)
            };
            overlay.look(look.big, look.label);
            UI.with(|u| *u.borrow_mut() = Some(Ui { bar, overlay }));
            windows::theme(&h);
            let a = h.clone();
            // Los clics propios pasan a través de la barra.
            s.mac.set_shield(move |on| {
                let (tx, rx) = std::sync::mpsc::channel();
                session::on_main(&a, move |ui, _| {
                    ui.bar.pass_clicks(on);
                    let _ = tx.send(());
                });
                let _ = rx.recv_timeout(std::time::Duration::from_millis(100));
            });
            let mac = s.mac.clone();
            std::thread::spawn(move || mac.refresh());
            tauri::async_runtime::spawn(mind::study(h.clone()));
            if let Some(job) = bench::parse(&args) {
                bench::start(h, job);
                return Ok(());
            }
            update::start(&h);
            tray::start(&h)?;
            if let Err(e) = h.global_shortcut().register(key.as_str()) {
                session::log(serde_json::json!({"kind": "shortcut", "error": e.to_string()}));
            }
            if !welcome.done {
                windows::open(&h, "welcome", "");
            }
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("Benteveo no pudo arrancar");
    app.run(|app, e| match e {
        // Abierta otra vez desde el Finder: si hay una ventana, macOS ya la trae adelante.
        RunEvent::Reopen { has_visible_windows, .. } if !has_visible_windows => session::open(app),
        // Cerrar Configuración no cierra Benteveo.
        RunEvent::ExitRequested { api, code: None, .. } => api.prevent_exit(),
        RunEvent::Exit => app.state::<Session>().updates.stop(),
        _ => {}
    });
}
