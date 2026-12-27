use std::fs;
use std::path::Path;
use std::process::Command;

use base64::Engine;
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_autostart::ManagerExt;
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_global_shortcut::GlobalShortcutExt;

use crate::clipboard;
use crate::config::{
    make_settings_payload, normalize_expiry, normalize_shortcut, resolve_offline_dir,
    save_config, save_offline_bytes, SettingsPayload,
};
use crate::elevation;
use crate::imaging;
use crate::shortcuts;
use crate::state::AppState;
use crate::tray::{build_tray_menu, APP_TRAY_ID};

#[derive(Debug, serde::Serialize)]
pub struct RuntimeStatus {
    pub is_windows: bool,
    pub is_elevated: bool,
}

#[tauri::command]
pub fn get_runtime_status() -> RuntimeStatus {
    RuntimeStatus {
        is_windows: cfg!(target_os = "windows"),
        is_elevated: elevation::is_elevated(),
    }
}

#[tauri::command]
pub fn restart_as_admin(app: AppHandle) -> Result<(), String> {
    elevation::restart_as_admin(&app)
}

#[tauri::command]
pub fn get_settings(app: AppHandle, state: State<'_, AppState>) -> SettingsPayload {
    let cfg = state
        .config
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone();
    let shortcut_error = state
        .shortcut_error
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone();
    let offline_save_dir = resolve_offline_dir(&app, &cfg.offline_save_dir)
        .to_string_lossy()
        .to_string();
    make_settings_payload(&cfg, shortcut_error, offline_save_dir)
}

#[tauri::command]
pub fn save_settings(
    app: AppHandle,
    state: State<'_, AppState>,
    shortcut: String,
    expiry: String,
    cloud_sending: bool,
    cloud_sending_shortcut: String,
    offline_save_dir: String,
) -> Result<SettingsPayload, String> {
    let new_shortcut = normalize_shortcut(&shortcut)?;
    let new_cloud_shortcut = if cloud_sending_shortcut.trim().is_empty() {
        String::new()
    } else {
        normalize_shortcut(&cloud_sending_shortcut)?
    };
    if !new_cloud_shortcut.is_empty()
        && shortcuts::same_hotkey(&new_shortcut, &new_cloud_shortcut)
    {
        return Err("Cloud sending shortcut must be different from the Image Hosting shortcut.".to_string());
    }
    let new_expiry = normalize_expiry(&expiry)?;
    let offline_dir = resolve_offline_dir(&app, &offline_save_dir);
    fs::create_dir_all(&offline_dir)
        .map_err(|e| format!("Could not create offline folder {}: {e}", offline_dir.display()))?;
    let offline_dir = offline_dir.to_string_lossy().to_string();
    let (old_shortcut, old_cloud_shortcut) = {
        let guard = state.config.lock().unwrap_or_else(|e| e.into_inner());
        (guard.shortcut.clone(), guard.cloud_sending_shortcut.clone())
    };

    match shortcuts::register_all(&app, &new_shortcut, &new_cloud_shortcut) {
        Ok(()) => {
            let cfg = {
                let mut guard = state.config.lock().unwrap_or_else(|e| e.into_inner());
                guard.shortcut = new_shortcut;
                guard.expiry = new_expiry;
                guard.cloud_sending = cloud_sending;
                guard.cloud_sending_shortcut = new_cloud_shortcut;
                guard.offline_save_dir = offline_dir.clone();
                guard.clone()
            };
            save_config(&state.config_path, &cfg)?;
            *state
                .shortcut_error
                .lock()
                .unwrap_or_else(|e| e.into_inner()) = None;
            Ok(make_settings_payload(&cfg, None, offline_dir))
        }
        Err(msg) => {
            let _ = shortcuts::register_all(&app, &old_shortcut, &old_cloud_shortcut);
            *state
                .shortcut_error
                .lock()
                .unwrap_or_else(|e| e.into_inner()) = Some(msg.clone());
            Err(msg)
        }
    }
}

#[tauri::command]
pub fn set_shortcut_recording(
    app: AppHandle,
    state: State<'_, AppState>,
    recording: bool,
) -> Result<(), String> {
    shortcuts::set_recording(recording);
    if recording {
        return app
            .global_shortcut()
            .unregister_all()
            .map_err(|err| err.to_string());
    }

    let (shortcut, cloud_shortcut) = {
        let guard = state.config.lock().unwrap_or_else(|e| e.into_inner());
        (
            guard.shortcut.clone(),
            guard.cloud_sending_shortcut.clone(),
        )
    };
    match shortcuts::register_all(&app, &shortcut, &cloud_shortcut) {
        Ok(()) => {
            *state
                .shortcut_error
                .lock()
                .unwrap_or_else(|e| e.into_inner()) = None;
            Ok(())
        }
        Err(msg) => {
            *state
                .shortcut_error
                .lock()
                .unwrap_or_else(|e| e.into_inner()) = Some(msg.clone());
            Err(msg)
        }
    }
}

#[tauri::command]
pub fn get_autostart(app: AppHandle) -> Result<bool, String> {
    app.autolaunch().is_enabled().map_err(|err| err.to_string())
}

#[tauri::command]
pub fn set_autostart(app: AppHandle, enabled: bool) -> Result<bool, String> {
    let manager = app.autolaunch();
    if enabled {
        manager.enable().map_err(|err| err.to_string())?;
    } else {
        manager.disable().map_err(|err| err.to_string())?;
    }
    manager.is_enabled().map_err(|err| err.to_string())
}

#[tauri::command]
pub async fn pick_offline_folder(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Option<String>, String> {
    let configured = state
        .config
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .offline_save_dir
        .clone();
    let current = resolve_offline_dir(&app, &configured);
    let start_dir = if current.is_dir() {
        current
    } else {
        current
            .parent()
            .filter(|parent| parent.is_dir())
            .map(Path::to_path_buf)
            .unwrap_or_else(|| app.path().home_dir().unwrap_or_default())
    };
    let mut picker = app.dialog().file();
    if start_dir.is_dir() {
        picker = picker.set_directory(&start_dir);
    }
    match picker.blocking_pick_folder() {
        Some(folder) => {
            let path = folder.into_path().map_err(|err| err.to_string())?;
            Ok(Some(path.to_string_lossy().to_string()))
        }
        None => Ok(None),
    }
}

#[tauri::command]
pub fn save_tokens(
    app: AppHandle,
    state: State<'_, AppState>,
    access_token: String,
    refresh_token: String,
    access_expires_at: i64,
    refresh_expires_at: i64,
    email: String,
) -> Result<SettingsPayload, String> {
    let access = access_token.trim().to_string();
    let refresh = refresh_token.trim().to_string();
    let logged_in = !refresh.is_empty();

    let cfg = {
        let mut guard = state.config.lock().unwrap_or_else(|e| e.into_inner());
        guard.access_token = access;
        guard.refresh_token = refresh;
        guard.access_expires_at = if logged_in {
            access_expires_at.max(0)
        } else {
            0
        };
        guard.refresh_expires_at = if logged_in {
            refresh_expires_at.max(0)
        } else {
            0
        };
        guard.account_email = if logged_in {
            email.trim().to_string()
        } else {
            String::new()
        };
        guard.logged_in = logged_in;
        guard.clone()
    };

    save_config(&state.config_path, &cfg)?;
    if let Some(tray) = app.tray_by_id(APP_TRAY_ID) {
        if let Ok(menu) = build_tray_menu(&app, cfg.logged_in) {
            let _ = tray.set_menu(Some(menu));
        }
    }
    let _ = app.emit("auth-changed", cfg.logged_in);
    let shortcut_error = state
        .shortcut_error
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone();
    let offline_save_dir = resolve_offline_dir(&app, &cfg.offline_save_dir)
        .to_string_lossy()
        .to_string();
    Ok(make_settings_payload(&cfg, shortcut_error, offline_save_dir))
}

#[tauri::command]
pub fn copy_text(state: State<'_, AppState>, text: String) -> Result<(), String> {
    clipboard::copy_text(&state, text)
}

#[tauri::command]
pub fn save_offline_copy(
    app: AppHandle,
    state: State<'_, AppState>,
    image_base64: String,
) -> Result<String, String> {
    const MAX_OFFLINE_BYTES: usize = 64 * 1024 * 1024;
    let image = base64::engine::general_purpose::STANDARD
        .decode(image_base64.as_bytes())
        .map_err(|e| format!("Invalid image data: {e}"))?;
    if image.len() > MAX_OFFLINE_BYTES {
        return Err("Image is too large to save offline.".to_string());
    }
    let png = if image.starts_with(&[0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]) {
        image
    } else if image.starts_with(b"RIFF") && image.get(8..12) == Some(b"WEBP") {
        imaging::webp_to_png(&image)?
    } else {
        return Err("Unsupported image format for offline save.".to_string());
    };
    let configured = state
        .config
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .offline_save_dir
        .clone();
    match save_offline_bytes(&app, &configured, &png) {
        Ok(path) => {
            let _ = app.emit("screenshot-saved-offline", path.clone());
            Ok(path)
        }
        Err(err) => {
            let _ = app.emit("screenshot-offline-error", err.clone());
            Err(err)
        }
    }
}

fn validate_browser_url(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 2048 {
        return Err("Invalid URL".to_string());
    }
    let allowed = |byte: u8| {
        byte.is_ascii_alphanumeric()
            || matches!(byte, b':' | b'/' | b'.' | b'-' | b'_' | b'?' | b'=' | b'#')
    };
    if !trimmed.bytes().all(allowed) {
        return Err("Refusing to open an untrusted URL".to_string());
    }
    let parsed = url::Url::parse(trimmed).map_err(|_| "Invalid URL".to_string())?;
    if parsed.scheme() != "https"
        || !parsed.username().is_empty()
        || parsed.password().is_some()
        || parsed.port().is_some()
    {
        return Err("Refusing to open an untrusted URL".to_string());
    }
    let host = parsed.host_str().unwrap_or("");
    if host != "ssdp.cc" && host != "docs.ssdp.cc" {
        return Err("Refusing to open an untrusted URL".to_string());
    }
    Ok(parsed.to_string())
}

#[tauri::command]
pub fn open_url(url: String) -> Result<(), String> {
    let safe_url = validate_browser_url(&url)?;

    #[cfg(target_os = "windows")]
    let mut command = {
        let mut c = Command::new("cmd");
        c.args(["/C", "start", "", &safe_url]);
        c
    };
    #[cfg(target_os = "macos")]
    let mut command = {
        let mut c = Command::new("open");
        c.arg(&safe_url);
        c
    };
    #[cfg(all(unix, not(target_os = "macos")))]
    let mut command = {
        let mut c = Command::new("xdg-open");
        c.arg(&safe_url);
        c
    };
    command
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("Could not open browser: {e}"))
}
