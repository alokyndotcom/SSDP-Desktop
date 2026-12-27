mod capture;
mod clipboard;
mod commands;
mod config;
mod elevation;
mod imaging;
mod integration;
mod shortcuts;
mod state;
mod tray;
mod updater;

use std::sync::atomic::AtomicBool;
use std::sync::Mutex;

use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Emitter, Manager, Runtime, WindowEvent};
use tauri_plugin_global_shortcut::ShortcutState;
use tauri_plugin_notification::NotificationExt;

use config::{load_config, save_config};
use state::AppState;
use tray::{build_tray_menu, show_settings, toggle_login, APP_TRAY_ID};

fn toggle_cloud_sending<R: Runtime>(app: &AppHandle<R>) {
    let state = app.state::<AppState>();
    let (enabled, cfg) = {
        let mut guard = state.config.lock().unwrap_or_else(|e| e.into_inner());
        guard.cloud_sending = !guard.cloud_sending;
        (guard.cloud_sending, guard.clone())
    };
    if let Err(err) = save_config(&state.config_path, &cfg) {
        eprintln!("[ssdp] could not save config: {err}");
    }
    let _ = app.emit("cloud-sending-changed", enabled);
    let _ = app
        .notification()
        .builder()
        .title("Cloud sending")
        .body(if enabled {
            "On - captures upload to SSDP"
        } else {
            "Off - captures stay local"
        })
        .show();
}

pub fn run() {
    let launched_elevated = std::env::args().any(|arg| arg == elevation::ELEVATED_ARG);
    if cfg!(target_os = "windows") && launched_elevated {
        std::thread::sleep(std::time::Duration::from_millis(800));
    }
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            show_settings(app);
        }))
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            None,
        ))
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, shortcut, event| {
                    if event.state() != ShortcutState::Pressed {
                        return;
                    }
                    let state = app.state::<AppState>();
                    let (primary, cloud) = {
                        let cfg = state.config.lock().unwrap_or_else(|e| e.into_inner());
                        (
                            cfg.shortcut.clone(),
                            cfg.cloud_sending_shortcut.clone(),
                        )
                    };
                    let pressed = shortcut.to_string();
                    if !cloud.trim().is_empty() && shortcuts::same_hotkey(&cloud, &pressed) {
                        toggle_cloud_sending(app);
                    } else if shortcuts::same_hotkey(&primary, &pressed) {
                        capture::begin_region_selection(app);
                    }
                })
                .build(),
        )
        .setup(move |app| {
            let config_path = app.path().app_config_dir()?.join("config.json");
            let mut cfg = load_config(&config_path);
            let config_existed = config_path.exists();
            cfg.logged_in = !cfg.refresh_token.trim().is_empty();
            let integrated = integration::apply(app.handle(), &mut cfg);
            if integrated || !config_existed {
                let _ = save_config(&config_path, &cfg);
            }

            let offline_dir = config::resolve_offline_dir(app.handle(), &cfg.offline_save_dir);
            if let Err(err) = std::fs::create_dir_all(&offline_dir) {
                eprintln!(
                    "[ssdp] could not create offline folder {}: {err}",
                    offline_dir.display()
                );
            }

            shortcuts::install(app.handle());
            let mut shortcut_error: Option<String> = None;
            if let Err(msg) = shortcuts::register_all(
                app.handle(),
                cfg.shortcut.as_str(),
                cfg.cloud_sending_shortcut.as_str(),
            ) {
                eprintln!("[ssdp] {msg}");
                shortcut_error = Some(msg);
            }

            let menu = build_tray_menu(app.handle(), cfg.logged_in)?;
            let icon = app
                .default_window_icon()
                .cloned()
                .ok_or_else(|| "Missing default window icon".to_string())?;

            TrayIconBuilder::with_id(APP_TRAY_ID)
                .icon(icon)
                .tooltip("SSDP")
                .menu(&menu)
                .show_menu_on_left_click(true)
                .on_menu_event(|app, event| match event.id().as_ref() {
                    "login" => toggle_login(app),
                    "check_updates" => {
                        show_settings(app);
                        let _ = app.emit_to("settings", "check-updates", ());
                    }
                    "settings" => show_settings(app),
                    "exit" => app.exit(0),
                    _ => {}
                })
                .build(app)?;

            let clipboard_tx = clipboard::spawn_clipboard_worker();

            app.manage(AppState {
                config: Mutex::new(cfg),
                shortcut_error: Mutex::new(shortcut_error),
                config_path,
                capture: Mutex::new(None),
                clipboard_tx: Mutex::new(clipboard_tx),
                selection_active: AtomicBool::new(false),
            });

            if let Some(window) = app.get_webview_window("settings") {
                let w = window.clone();
                window.on_window_event(move |event| {
                    if let WindowEvent::CloseRequested { api, .. } = event {
                        api.prevent_close();
                        let _ = w.hide();
                    }
                });
            }

            capture::prewarm_overlay(app.handle());

            let shortcut_hint = app
                .state::<AppState>()
                .config
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .shortcut
                .clone();
            let _ = app
                .notification()
                .builder()
                .title("SSDP is running")
                .body(format!(
                    "Press {shortcut_hint} to capture and share. Open Settings from your tray."
                ))
                .show();

            if launched_elevated {
                show_settings(app.handle());
            }

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_settings,
            commands::get_runtime_status,
            commands::restart_as_admin,
            commands::save_settings,
            commands::set_shortcut_recording,
            commands::get_autostart,
            commands::set_autostart,
            commands::pick_offline_folder,
            commands::save_tokens,
            commands::copy_text,
            commands::save_offline_copy,
            commands::open_url,
            capture::get_overlay_snapshot,
            capture::complete_selection,
            capture::cancel_selection,
            updater::check_for_update,
            updater::install_update,
            updater::restart_app,
        ])
        .run(tauri::generate_context!())
        .expect("error while running SSDP");
}
