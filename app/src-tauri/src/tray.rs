//! El ícono de la barra de menú.

use crate::{
    session::{self, State},
    windows,
};
use benteveo_core::i18n::locale;
use tauri::{
    AppHandle, Manager, Wry,
    menu::{CheckMenuItemBuilder, Menu, MenuBuilder, MenuItemBuilder, SubmenuBuilder},
    tray::TrayIconBuilder,
};

pub fn start(app: &AppHandle) -> tauri::Result<()> {
    TrayIconBuilder::with_id("tray")
        .icon_templated(tauri::include_image!("icons/tray.png"))
        .menu(&menu(app, &[], None)?)
        .on_menu_event(|app, e| match e.id().as_ref() {
            "open" => session::open(app),
            "settings" => windows::open(app, "settings", ""),
            "models" => windows::open(app, "settings", "models"),
            "update" => windows::open(app, "settings", "about"),
            "quit" => app.exit(0),
            slot => {
                let (app, slot) = (app.clone(), slot.to_string());
                tauri::async_runtime::spawn(async move {
                    let s: State = app.state();
                    if let Some(m) = s.known(&slot).await {
                        s.choose(m);
                        session::warm(&app).await;
                    }
                    refresh(&app);
                });
            }
        })
        .build(app)?;
    refresh(app);
    Ok(())
}

fn menu(app: &AppHandle, models: &[(String, String)], now: Option<&str>) -> tauri::Result<Menu<Wry>> {
    let s: State = app.state();
    let l = locale(&s.prefs.read().unwrap().ui_lang());
    let item = |id: &str, key: &str| MenuItemBuilder::with_id(id, l.ui(key, &[])).build(app);
    let mut sub = SubmenuBuilder::with_id(app, "model", l.ui("model", &[]));
    for (slot, name) in models {
        sub = sub.item(&CheckMenuItemBuilder::with_id(slot, name).checked(now == Some(slot)).build(app)?);
    }
    if !models.is_empty() {
        sub = sub.separator();
    }
    let sub = sub.item(&item("models", "tray_models")?).build()?;
    let mut m = MenuBuilder::new(app);
    if let Some(v) = s.updates.waiting() {
        m = m.item(&MenuItemBuilder::with_id("update", l.ui("tray_update", &[("x", &v)])).build(app)?).separator();
    }
    m.item(&item("open", "tray_open")?).item(&sub).item(&item("settings", "tray_settings")?).separator().item(&item("quit", "tray_quit")?).build()
}

/// Los modelos de esta compu y los de afuera que ya se aceptaron, sin los apagados.
pub fn refresh(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let s: State = app.state();
        let now = s.resolve_model().await.map(|m| m.0);
        let mut list: Vec<(String, String)> = s.local().await.iter().map(|m| (m.slot(), m.name.clone())).collect();
        if let Some(m) = &now
            && !list.iter().any(|x| x.0 == m.slot())
        {
            list.push((m.slot(), m.name.clone()));
        }
        let a = app.clone();
        let _ = app.run_on_main_thread(move || {
            if let (Some(t), Ok(m)) = (a.tray_by_id("tray"), menu(&a, &list, now.map(|m| m.slot()).as_deref())) {
                let _ = t.set_menu(Some(m));
            }
        });
    });
}
