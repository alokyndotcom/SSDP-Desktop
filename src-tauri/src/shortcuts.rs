use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;

use tauri::AppHandle;
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut};

static PRINTSCREEN_MODE: AtomicBool = AtomicBool::new(false);
static PRINTSCREEN_PASSTHROUGH: AtomicBool = AtomicBool::new(false);
#[cfg(target_os = "windows")]
static HOOK_READY: AtomicBool = AtomicBool::new(false);
static APP_HANDLE: OnceLock<AppHandle> = OnceLock::new();

fn is_printscreen(shortcut: &str) -> bool {
    shortcut.trim().eq_ignore_ascii_case("PrintScreen")
}

pub fn install(app: &AppHandle) {
    let _ = APP_HANDLE.set(app.clone());
    #[cfg(target_os = "windows")]
    {
        let ok = win_hook::install();
        HOOK_READY.store(ok, Ordering::Relaxed);
        if !ok {
            eprintln!("[ssdp] could not install PrintScreen keyboard hook");
        }
    }
}

pub fn set_recording(recording: bool) {
    PRINTSCREEN_PASSTHROUGH.store(recording, Ordering::Relaxed);
    #[cfg(target_os = "windows")]
    {
        win_hook::reset_swallowed();
        if !recording {
            win_hook::disable_snipping_tool();
        }
    }
}

pub fn same_hotkey(a: &str, b: &str) -> bool {
    let (Ok(left), Ok(right)) = (a.parse::<Shortcut>(), b.parse::<Shortcut>()) else {
        return false;
    };
    left.mods == right.mods && left.key == right.key
}

fn register_extra(app: &AppHandle, shortcut: &str) -> Result<(), String> {
    let trimmed = shortcut.trim();
    if trimmed.is_empty() {
        return Ok(());
    }
    app.global_shortcut()
        .register(trimmed)
        .map_err(|err| format!("Could not register cloud sending shortcut '{trimmed}': {err}"))
}

pub fn register_all(app: &AppHandle, primary: &str, cloud: &str) -> Result<(), String> {
    let printscreen = is_printscreen(primary);

    #[cfg(target_os = "windows")]
    if printscreen {
        win_hook::disable_snipping_tool();
        if HOOK_READY.load(Ordering::Relaxed) {
            PRINTSCREEN_MODE.store(true, Ordering::Relaxed);
            let _ = app.global_shortcut().unregister_all();
            let _ = app.global_shortcut().register(primary);
            register_extra(app, cloud)?;
            return Ok(());
        }
    }

    PRINTSCREEN_MODE.store(false, Ordering::Relaxed);

    #[cfg(target_os = "linux")]
    let released = if printscreen {
        release_desktop_printscreen()
    } else {
        Vec::new()
    };

    let _ = app.global_shortcut().unregister_all();
    if let Err(err) = app.global_shortcut().register(primary) {
        #[cfg(target_os = "linux")]
        if !released.is_empty() {
            restore_desktop_printscreen(&released);
        }
        #[cfg(not(target_os = "linux"))]
        let _ = printscreen;
        return Err(format!("Could not register '{primary}': {err}"));
    }
    register_extra(app, cloud)?;
    Ok(())
}

#[cfg(target_os = "linux")]
fn gsettings_get(schema: &str, key: &str) -> Option<String> {
    let output = std::process::Command::new("gsettings")
        .args(["get", schema, key])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    String::from_utf8(output.stdout)
        .ok()
        .map(|value| value.trim().to_string())
}

#[cfg(target_os = "linux")]
fn gsettings_set(schema: &str, key: &str, value: &str) -> bool {
    std::process::Command::new("gsettings")
        .args(["set", schema, key, value])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map(|status| status.success())
        .unwrap_or(false)
}

#[cfg(target_os = "linux")]
fn release_desktop_printscreen() -> Vec<(String, String, String)> {
    let wayland = std::env::var("WAYLAND_DISPLAY").is_ok()
        || std::env::var("XDG_SESSION_TYPE")
            .map(|value| value.eq_ignore_ascii_case("wayland"))
            .unwrap_or(false);
    if wayland {
        return Vec::new();
    }

    let targets = [
        ("org.cinnamon.desktop.keybindings.media-keys", "screenshot"),
        ("org.gnome.shell.keybindings", "show-screenshot-ui"),
        ("org.gnome.settings-daemon.plugins.media-keys", "screenshot"),
        ("org.mate.control-center.keybinding", "screenshot"),
    ];
    let mut released = Vec::new();
    for (schema, key) in targets {
        let Some(original) = gsettings_get(schema, key) else {
            continue;
        };
        if original.contains("Print") && original != "[]" && gsettings_set(schema, key, "[]") {
            released.push((schema.to_string(), key.to_string(), original));
        }
    }
    released
}

#[cfg(target_os = "linux")]
fn restore_desktop_printscreen(released: &[(String, String, String)]) {
    for (schema, key, value) in released {
        let _ = gsettings_set(schema, key, value);
    }
}

#[cfg(target_os = "windows")]
mod win_hook {
    use std::mem::zeroed;
    use std::ptr;
    use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
    use std::sync::mpsc;
    use std::time::{Duration, SystemTime, UNIX_EPOCH};

    use windows_sys::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        GetAsyncKeyState, VK_CONTROL, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT, VK_SNAPSHOT,
    };
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER,
        KEY_QUERY_VALUE, KEY_SET_VALUE, REG_DWORD,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CallNextHookEx, DispatchMessageW, GetMessageW, PeekMessageW, SendMessageTimeoutW,
        SetTimer, SetWindowsHookExW, TranslateMessage, UnhookWindowsHookEx, KBDLLHOOKSTRUCT, MSG,
        PM_NOREMOVE, WH_KEYBOARD_LL, WM_KEYDOWN, WM_KEYUP, WM_SETTINGCHANGE, WM_SYSKEYDOWN,
        WM_SYSKEYUP, WM_TIMER,
    };

    use super::{APP_HANDLE, PRINTSCREEN_MODE, PRINTSCREEN_PASSTHROUGH};

    static LAST_TRIGGER: AtomicU64 = AtomicU64::new(0);
    static PRINTSCREEN_SWALLOWED: AtomicBool = AtomicBool::new(false);

    pub fn reset_swallowed() {
        PRINTSCREEN_SWALLOWED.store(false, Ordering::Relaxed);
    }

    fn key_down(vk: i32) -> bool {
        unsafe { GetAsyncKeyState(vk) < 0 }
    }

    fn is_plain_printscreen(info: &KBDLLHOOKSTRUCT) -> bool {
        if info.vkCode != VK_SNAPSHOT as u32 {
            return false;
        }
        !(key_down(VK_CONTROL as i32)
            || key_down(VK_MENU as i32)
            || key_down(VK_SHIFT as i32)
            || key_down(VK_LWIN as i32)
            || key_down(VK_RWIN as i32))
    }

    unsafe extern "system" fn hook_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        if code >= 0
            && PRINTSCREEN_MODE.load(Ordering::Relaxed)
            && !PRINTSCREEN_PASSTHROUGH.load(Ordering::Relaxed)
        {
            let message = wparam as u32;
            let info = *(lparam as *const KBDLLHOOKSTRUCT);
            if info.vkCode == VK_SNAPSHOT as u32 {
                if PRINTSCREEN_SWALLOWED.load(Ordering::Relaxed) {
                    if message == WM_KEYUP || message == WM_SYSKEYUP {
                        PRINTSCREEN_SWALLOWED.store(false, Ordering::Relaxed);
                    }
                    return 1;
                }
                if (message == WM_KEYDOWN || message == WM_SYSKEYDOWN)
                    && is_plain_printscreen(&info)
                {
                    PRINTSCREEN_SWALLOWED.store(true, Ordering::Relaxed);
                    let now = SystemTime::now()
                        .duration_since(UNIX_EPOCH)
                        .map(|d| d.as_millis() as u64)
                        .unwrap_or(0);
                    let last = LAST_TRIGGER.load(Ordering::Relaxed);
                    if now.saturating_sub(last) >= 350 {
                        LAST_TRIGGER.store(now, Ordering::Relaxed);
                        if let Some(app) = APP_HANDLE.get() {
                            let app = app.clone();
                            std::thread::spawn(move || {
                                crate::capture::begin_region_selection(&app);
                            });
                        }
                    }
                    return 1;
                }
            }
        }
        CallNextHookEx(ptr::null_mut(), code, wparam, lparam)
    }

    unsafe fn registry_value_is_zero(key: HKEY, name: &[u16]) -> bool {
        let mut value: u32 = 0;
        let mut value_size: u32 = std::mem::size_of::<u32>() as u32;
        let mut value_type: u32 = 0;
        RegQueryValueExW(
            key,
            name.as_ptr(),
            ptr::null(),
            &mut value_type,
            &mut value as *mut u32 as *mut u8,
            &mut value_size,
        ) == 0
            && value_type == REG_DWORD
            && value_size == std::mem::size_of::<u32>() as u32
            && value == 0
    }

    pub fn disable_snipping_tool() {
        let subkey: Vec<u16> = "Control Panel\\Keyboard"
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        let names: Vec<Vec<u16>> = [
            "PrintScreenKeyForSnippingEnabled",
            "PrintScreenKeyForSnippingTool",
        ]
        .into_iter()
        .map(|value_name| value_name.encode_utf16().chain(std::iter::once(0)).collect())
        .collect();
        unsafe {
            let mut key: HKEY = ptr::null_mut();
            if RegOpenKeyExW(
                HKEY_CURRENT_USER,
                subkey.as_ptr(),
                0,
                KEY_QUERY_VALUE | KEY_SET_VALUE,
                &mut key,
            ) != 0
            {
                return;
            }
            let all_zero = names
                .iter()
                .all(|name| registry_value_is_zero(key, name.as_slice()));
            if all_zero {
                RegCloseKey(key);
                return;
            }
            let value: u32 = 0;
            for name in &names {
                let _ = RegSetValueExW(
                    key,
                    name.as_ptr(),
                    0,
                    REG_DWORD,
                    &value as *const u32 as *const u8,
                    std::mem::size_of::<u32>() as u32,
                );
            }
            RegCloseKey(key);

            let section: Vec<u16> = "Control Panel\\Keyboard"
                .encode_utf16()
                .chain(std::iter::once(0))
                .collect();
            let mut result: usize = 0;
            SendMessageTimeoutW(
                0xFFFFusize as *mut core::ffi::c_void,
                WM_SETTINGCHANGE,
                0,
                section.as_ptr() as LPARAM,
                0x0002,
                100,
                &mut result,
            );
        }
    }

    pub fn install() -> bool {
        disable_snipping_tool();
        let (tx, rx) = mpsc::sync_channel::<bool>(1);
        std::thread::spawn(move || unsafe {
            let mut queue_msg: MSG = zeroed();
            PeekMessageW(&mut queue_msg, ptr::null_mut(), 0, 0, PM_NOREMOVE);
            let mut hook = SetWindowsHookExW(
                WH_KEYBOARD_LL,
                Some(hook_proc),
                GetModuleHandleW(ptr::null()),
                0,
            );
            if hook.is_null() {
                let _ = tx.send(false);
                return;
            }
            let _ = tx.send(true);
            SetTimer(ptr::null_mut(), 0, 15_000, None);
            let mut msg: MSG = zeroed();
            while GetMessageW(&mut msg, ptr::null_mut(), 0, 0) > 0 {
                if msg.message == WM_TIMER {
                    if PRINTSCREEN_MODE.load(Ordering::Relaxed) {
                        disable_snipping_tool();
                    }
                    let replacement = SetWindowsHookExW(
                        WH_KEYBOARD_LL,
                        Some(hook_proc),
                        GetModuleHandleW(ptr::null()),
                        0,
                    );
                    if !replacement.is_null() {
                        if !hook.is_null() {
                            UnhookWindowsHookEx(hook);
                        }
                        hook = replacement;
                    }
                    continue;
                }
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            if !hook.is_null() {
                UnhookWindowsHookEx(hook);
            }
        });
        rx.recv_timeout(Duration::from_secs(3)).unwrap_or(false)
    }
}
