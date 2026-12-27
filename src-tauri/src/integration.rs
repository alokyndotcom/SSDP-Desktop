use crate::config::Config;
#[allow(unused_imports)]
use tauri::Manager;
use tauri::{AppHandle, Runtime};
use tauri_plugin_autostart::ManagerExt;

pub fn apply<R: Runtime>(app: &AppHandle<R>, cfg: &mut Config) -> bool {
    #[cfg(target_os = "linux")]
    {
        let Some(appimage) = app.env().appimage.clone() else {
            return false;
        };
        let appimage = appimage.to_string_lossy().to_string();
        let mut changed = ensure_desktop_entry(&appimage);
        let first_run = !cfg.desktop_setup_done;
        let path_changed = !cfg.appimage_path.is_empty() && cfg.appimage_path != appimage;

        if first_run {
            let _ = app.autolaunch().enable();
        } else if path_changed && app.autolaunch().is_enabled().unwrap_or(false) {
            let _ = app.autolaunch().enable();
        }

        if first_run || path_changed {
            cfg.desktop_setup_done = true;
            cfg.appimage_path = appimage;
            changed = true;
        }
        changed
    }

    #[cfg(target_os = "windows")]
    {
        if !cfg.desktop_setup_done {
            let _ = app.autolaunch().enable();
            cfg.desktop_setup_done = true;
            return true;
        }
        false
    }

    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    {
        let _ = (app, cfg);
        false
    }
}

#[cfg(target_os = "linux")]
const ICON: &[u8] = include_bytes!("../icons/128x128@2x.png");

#[cfg(target_os = "linux")]
fn desktop_quote(value: &str) -> String {
    let escaped = value
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('`', "\\`")
        .replace('$', "\\$");
    format!("\"{escaped}\"")
}

#[cfg(target_os = "linux")]
fn desktop_entry(appimage: &str, icon_path: &str) -> String {
    format!(
        "[Desktop Entry]\n\
         Type=Application\n\
         Name=SSDP\n\
         Comment=Screenshot to link, from your tray\n\
         Exec={} %u\n\
         Icon={icon_path}\n\
         Terminal=false\n\
         Categories=Utility;Graphics;\n\
         StartupWMClass=ssdp\n\
         StartupNotify=false\n",
        desktop_quote(appimage)
    )
}

#[cfg(target_os = "linux")]
fn write_if_changed(path: &std::path::Path, bytes: &[u8]) -> bool {
    if std::fs::read(path).map(|current| current == bytes).unwrap_or(false) {
        return false;
    }
    if let Some(parent) = path.parent() {
        if std::fs::create_dir_all(parent).is_err() {
            return false;
        }
    }
    std::fs::write(path, bytes).is_ok()
}

#[cfg(target_os = "linux")]
fn ensure_desktop_entry(appimage: &str) -> bool {
    let Some(home) = crate::config::home_dir() else {
        return false;
    };
    let data_home = std::env::var_os("XDG_DATA_HOME")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| home.join(".local").join("share"));
    let apps_dir = data_home.join("applications");
    let icon_path = data_home
        .join("icons")
        .join("hicolor")
        .join("256x256")
        .join("apps")
        .join("ssdp.png");
    let desktop_path = apps_dir.join("ssdp.desktop");

    let icon_changed = write_if_changed(&icon_path, ICON);
    let icon_str = icon_path.to_string_lossy();
    let content = desktop_entry(appimage, &icon_str);
    let entry_changed = write_if_changed(&desktop_path, content.as_bytes());

    if entry_changed || icon_changed {
        let _ = std::process::Command::new("update-desktop-database")
            .arg(&apps_dir)
            .status();
    }

    entry_changed || icon_changed
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::desktop_entry;

    #[test]
    fn desktop_entry_quotes_paths() {
        let entry = desktop_entry("/home/user/My Apps/SSDP.AppImage", "/home/user/share/ssdp.png");
        assert!(entry.contains("Exec=\"/home/user/My Apps/SSDP.AppImage\" %u"));
        assert!(entry.contains("Icon=/home/user/share/ssdp.png"));
        assert!(entry.contains("Name=SSDP"));
    }

    #[test]
    fn desktop_entry_escapes_special_chars() {
        let entry = desktop_entry("/tmp/a\"b$c\\d.AppImage", "/tmp/icon.png");
        assert!(entry.contains("Exec=\"/tmp/a\\\"b\\$c\\\\d.AppImage\" %u"));
    }
}
