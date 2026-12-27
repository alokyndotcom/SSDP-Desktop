use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, Emitter};
use tauri_plugin_updater::{Update, UpdaterExt};

#[derive(Debug, Clone, Serialize)]
pub struct UpdateInfo {
    pub available: bool,
    pub current_version: String,
    pub version: Option<String>,
    pub notes: Option<String>,
    pub date: Option<String>,
    pub install_supported: bool,
}

fn install_supported() -> bool {
    #[cfg(target_os = "linux")]
    {
        std::env::var_os("APPIMAGE").is_some()
    }
    #[cfg(not(target_os = "linux"))]
    {
        true
    }
}

#[derive(Debug, Clone, Serialize)]
struct UpdateProgress {
    stage: &'static str,
    downloaded: u64,
    total: Option<u64>,
}

async fn fetch_update(app: &AppHandle) -> Result<Option<Update>, String> {
    let updater = app
        .updater_builder()
        .timeout(Duration::from_secs(20))
        .build()
        .map_err(|err| {
            eprintln!("[ssdp] updater build failed: {err}");
            err.to_string()
        })?;
    updater.check().await.map_err(|err| {
        eprintln!("[ssdp] update check failed: {err}");
        err.to_string()
    })
}

#[tauri::command]
pub async fn check_for_update(app: AppHandle) -> Result<UpdateInfo, String> {
    let current_version = app.package_info().version.to_string();
    match fetch_update(&app).await? {
        Some(update) => Ok(UpdateInfo {
            available: true,
            current_version,
            notes: update
                .body
                .clone()
                .filter(|body| !body.trim().is_empty()),
            date: update.date.map(|date| date.to_string()),
            version: Some(update.version.clone()),
            install_supported: install_supported(),
        }),
        None => Ok(UpdateInfo {
            available: false,
            current_version,
            version: None,
            notes: None,
            date: None,
            install_supported: install_supported(),
        }),
    }
}

#[tauri::command]
pub async fn install_update(app: AppHandle) -> Result<String, String> {
    #[cfg(target_os = "linux")]
    if std::env::var_os("APPIMAGE").is_none() {
        return Err("Automatic updates require the AppImage build.".to_string());
    }
    let update = fetch_update(&app)
        .await?
        .ok_or_else(|| "SSDP is already up to date.".to_string())?;
    let version = update.version.clone();
    let progress_app = app.clone();
    let install_app = app.clone();
    let _ = app.emit(
        "update-progress",
        UpdateProgress {
            stage: "downloading",
            downloaded: 0,
            total: None,
        },
    );

    let mut downloaded: u64 = 0;
    update
        .download_and_install(
            move |chunk_len, total| {
                downloaded = downloaded.saturating_add(chunk_len as u64);
                let _ = progress_app.emit(
                    "update-progress",
                    UpdateProgress {
                        stage: "downloading",
                        downloaded,
                        total,
                    },
                );
            },
            move || {
                let _ = install_app.emit(
                    "update-progress",
                    UpdateProgress {
                        stage: "installing",
                        downloaded: 0,
                        total: None,
                    },
                );
            },
        )
        .await
        .map_err(|err| err.to_string())?;

    let _ = app.emit(
        "update-progress",
        UpdateProgress {
            stage: "installed",
            downloaded: 0,
            total: None,
        },
    );
    #[cfg(target_os = "windows")]
    {
        Ok(version)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = version;
        app.restart()
    }
}

#[tauri::command]
pub fn restart_app(app: AppHandle) {
    app.restart();
}
