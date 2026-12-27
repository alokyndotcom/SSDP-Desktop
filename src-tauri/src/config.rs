use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, Runtime};

pub const DEFAULT_SHORTCUT: &str = "PrintScreen";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Config {
    #[serde(default = "default_shortcut")]
    pub shortcut: String,
    #[serde(default)]
    pub logged_in: bool,
    #[serde(default)]
    pub access_token: String,
    #[serde(default)]
    pub refresh_token: String,
    #[serde(default)]
    pub access_expires_at: i64,
    #[serde(default)]
    pub refresh_expires_at: i64,
    #[serde(default)]
    pub account_email: String,
    #[serde(default = "default_expiry")]
    pub expiry: String,
    #[serde(default = "default_true")]
    pub cloud_sending: bool,
    #[serde(default)]
    pub cloud_sending_shortcut: String,
    #[serde(default)]
    pub offline_save_dir: String,
    #[serde(default)]
    pub desktop_setup_done: bool,
    #[serde(default)]
    pub appimage_path: String,
}

fn default_shortcut() -> String {
    DEFAULT_SHORTCUT.to_string()
}

fn default_expiry() -> String {
    "never".to_string()
}

fn default_true() -> bool {
    true
}

impl Default for Config {
    fn default() -> Self {
        Self {
            shortcut: default_shortcut(),
            logged_in: false,
            access_token: String::new(),
            refresh_token: String::new(),
            access_expires_at: 0,
            refresh_expires_at: 0,
            account_email: String::new(),
            expiry: default_expiry(),
            cloud_sending: true,
            cloud_sending_shortcut: String::new(),
            offline_save_dir: String::new(),
            desktop_setup_done: false,
            appimage_path: String::new(),
        }
    }
}

#[derive(Debug, Serialize)]
pub struct SettingsPayload {
    pub shortcut: String,
    pub logged_in: bool,
    pub version: String,
    pub shortcut_error: Option<String>,
    pub expiry: String,
    pub cloud_sending: bool,
    pub cloud_sending_shortcut: String,
    pub offline_save_dir: String,
    pub account_email: String,
    pub access_token: String,
    pub refresh_token: String,
    pub access_expires_at: i64,
    pub refresh_expires_at: i64,
}

pub fn make_settings_payload(
    cfg: &Config,
    shortcut_error: Option<String>,
    offline_save_dir: String,
) -> SettingsPayload {
    SettingsPayload {
        shortcut: cfg.shortcut.clone(),
        logged_in: cfg.logged_in,
        version: env!("CARGO_PKG_VERSION").to_string(),
        shortcut_error,
        expiry: cfg.expiry.clone(),
        cloud_sending: cfg.cloud_sending,
        cloud_sending_shortcut: cfg.cloud_sending_shortcut.clone(),
        offline_save_dir,
        account_email: cfg.account_email.clone(),
        access_token: cfg.access_token.clone(),
        refresh_token: cfg.refresh_token.clone(),
        access_expires_at: cfg.access_expires_at,
        refresh_expires_at: cfg.refresh_expires_at,
    }
}

pub fn normalize_expiry(input: &str) -> Result<String, String> {
    match input.trim() {
        "never" | "1h" | "1d" | "1w" | "1m" => Ok(input.trim().to_string()),
        _ => Err("Expiry must be one of: never, 1h, 1d, 1w, 1m".to_string()),
    }
}

pub fn normalize_shortcut(input: &str) -> Result<String, String> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err("Shortcut cannot be empty".to_string());
    }
    let normalized = match trimmed.to_ascii_lowercase().as_str() {
        "print" | "prtsc" | "printscreen" | "print screen" | "prt sc" => {
            DEFAULT_SHORTCUT.to_string()
        }
        _ => trimmed.to_string(),
    };
    normalized
        .parse::<tauri_plugin_global_shortcut::Shortcut>()
        .map_err(|err| format!("Unsupported shortcut '{normalized}': {err}"))?;
    Ok(normalized)
}

pub fn home_dir() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
}

pub fn default_offline_dir<R: Runtime>(app: &AppHandle<R>) -> PathBuf {
    if let Ok(pictures) = app.path().picture_dir() {
        return pictures.join("SSDP");
    }
    home_dir()
        .map(|home| home.join("Pictures").join("SSDP"))
        .unwrap_or_else(|| PathBuf::from("SSDP"))
}

pub fn resolve_offline_dir<R: Runtime>(app: &AppHandle<R>, configured: &str) -> PathBuf {
    let trimmed = configured.trim();
    if trimmed.is_empty() {
        return default_offline_dir(app);
    }
    if trimmed == "~" {
        if let Some(home) = home_dir() {
            return home;
        }
    }
    if let Some(rest) = trimmed
        .strip_prefix("~/")
        .or_else(|| trimmed.strip_prefix("~\\"))
    {
        if let Some(home) = home_dir() {
            return home.join(rest);
        }
    }
    PathBuf::from(trimmed)
}

pub fn offline_file_stamp() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let days = secs.div_euclid(86_400);
    let sod = secs.rem_euclid(86_400);
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let mut year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    if month <= 2 {
        year += 1;
    }
    format!(
        "{:04}{:02}{:02}-{:02}{:02}{:02}",
        year,
        month,
        day,
        sod / 3600,
        (sod % 3600) / 60,
        sod % 60
    )
}

pub fn save_offline_bytes<R: Runtime>(
    app: &AppHandle<R>,
    configured: &str,
    bytes: &[u8],
) -> Result<String, String> {
    let dir = resolve_offline_dir(app, configured);
    fs::create_dir_all(&dir)
        .map_err(|e| format!("Could not create offline folder {}: {e}", dir.display()))?;

    let stamp = offline_file_stamp();
    let mut path = dir.join(format!("ssdp-{stamp}.png"));
    let mut suffix = 2u32;
    while path.exists() {
        path = dir.join(format!("ssdp-{stamp}-{suffix}.png"));
        suffix += 1;
    }
    fs::write(&path, bytes).map_err(|e| format!("Could not save {}: {e}", path.display()))?;
    Ok(path.to_string_lossy().to_string())
}

pub fn load_config(path: &Path) -> Config {
    fs::read_to_string(path)
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default()
}

pub fn save_config(path: &Path, cfg: &Config) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Could not create config dir: {e}"))?;
    }
    let json = serde_json::to_string_pretty(cfg).map_err(|e| e.to_string())?;

    #[cfg(unix)]
    {
        use std::io::Write;
        use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};

        let mut file = fs::OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(true)
            .mode(0o600)
            .open(path)
            .map_err(|e| format!("Could not write config: {e}"))?;
        file.set_permissions(fs::Permissions::from_mode(0o600))
            .map_err(|e| format!("Could not secure config file: {e}"))?;
        file.write_all(json.as_bytes())
            .map_err(|e| format!("Could not write config: {e}"))
    }

    #[cfg(not(unix))]
    {
        fs::write(path, json).map_err(|e| format!("Could not write config: {e}"))
    }
}
