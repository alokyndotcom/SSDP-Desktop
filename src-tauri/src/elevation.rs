use tauri::AppHandle;

pub const ELEVATED_ARG: &str = "--elevated";

pub fn is_elevated() -> bool {
    #[cfg(target_os = "windows")]
    {
        windows::is_elevated()
    }
    #[cfg(not(target_os = "windows"))]
    {
        false
    }
}

pub fn restart_as_admin(app: &AppHandle) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        windows::restart_as_admin(app)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = app;
        Err("Restart as administrator is only available on Windows.".to_string())
    }
}

#[cfg(target_os = "windows")]
mod windows {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use std::ptr;

    use tauri::AppHandle;
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
    use windows_sys::Win32::Security::{
        GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY,
    };
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    fn wide(value: &OsStr) -> Vec<u16> {
        value.encode_wide().chain(std::iter::once(0)).collect()
    }

    pub fn is_elevated() -> bool {
        unsafe {
            let mut token: HANDLE = ptr::null_mut();
            if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
                return false;
            }
            let mut elevation = TOKEN_ELEVATION::default();
            let mut size: u32 = 0;
            let ok = GetTokenInformation(
                token,
                TokenElevation,
                &mut elevation as *mut TOKEN_ELEVATION as *mut core::ffi::c_void,
                std::mem::size_of::<TOKEN_ELEVATION>() as u32,
                &mut size,
            );
            CloseHandle(token);
            ok != 0 && elevation.TokenIsElevated != 0
        }
    }

    pub fn restart_as_admin(app: &AppHandle) -> Result<(), String> {
        let exe = std::env::current_exe().map_err(|err| format!("Could not locate SSDP: {err}"))?;
        let verb = wide(OsStr::new("runas"));
        let file = wide(exe.as_os_str());
        let params = wide(OsStr::new(super::ELEVATED_ARG));
        let result = unsafe {
            ShellExecuteW(
                ptr::null_mut(),
                verb.as_ptr(),
                file.as_ptr(),
                params.as_ptr(),
                ptr::null(),
                SW_SHOWNORMAL,
            )
        };
        let code = result as isize;
        if code > 32 {
            tauri_plugin_single_instance::destroy(app);
            app.exit(0);
            Ok(())
        } else {
            let message = match code {
                5 => "Windows denied administrator access.",
                1223 => "Administrator permission was cancelled.",
                _ => "Could not start SSDP as administrator.",
            };
            Err(message.to_string())
        }
    }
}
