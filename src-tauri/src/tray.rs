use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::{AppHandle, Emitter, Manager, Runtime};

use crate::config::save_config;
use crate::state::AppState;

pub const APP_TRAY_ID: &str = "main-tray";

pub fn build_tray_menu<R: Runtime>(app: &AppHandle<R>, logged_in: bool) -> tauri::Result<Menu<R>> {
    let login_label = if logged_in { "Logout" } else { "Login…" };
    let login_item = MenuItem::with_id(app, "login", login_label, true, None::<&str>)?;
    let check_updates_item = MenuItem::with_id(
        app,
        "check_updates",
        "Check for Updates…",
        true,
        None::<&str>,
    )?;
    let settings_item = MenuItem::with_id(app, "settings", "Settings…", true, None::<&str>)?;
    let separator = PredefinedMenuItem::separator(app)?;
    let exit_item = MenuItem::with_id(app, "exit", "Exit", true, None::<&str>)?;

    Menu::with_items(
        app,
        &[
            &login_item,
            &check_updates_item,
            &settings_item,
            &separator,
            &exit_item,
        ],
    )
}

pub fn show_settings<R: Runtime>(app: &AppHandle<R>) {
    if let Some(window) = app.get_webview_window("settings") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}

pub fn toggle_login<R: Runtime>(app: &AppHandle<R>) {
    let state = app.state::<AppState>();
    let logged_in = state
        .config
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .logged_in;

    if !logged_in {
        show_settings(app);
        let _ = app.emit_to("settings", "focus-connect", ());
        return;
    }

    let cfg = {
        let mut guard = state.config.lock().unwrap_or_else(|e| e.into_inner());
        guard.access_token.clear();
        guard.refresh_token.clear();
        guard.access_expires_at = 0;
        guard.refresh_expires_at = 0;
        guard.account_email.clear();
        guard.logged_in = false;
        guard.clone()
    };

    if let Some(tray) = app.tray_by_id(APP_TRAY_ID) {
        match build_tray_menu(app, cfg.logged_in) {
            Ok(menu) => {
                if let Err(e) = tray.set_menu(Some(menu)) {
                    eprintln!("[ssdp] could not update tray menu: {e}");
                }
            }
            Err(e) => eprintln!("[ssdp] could not rebuild tray menu: {e}"),
        }
    }

    if let Err(e) = save_config(&state.config_path, &cfg) {
        eprintln!("[ssdp] could not save config: {e}");
    }

    let _ = app.emit("auth-changed", false);
}
