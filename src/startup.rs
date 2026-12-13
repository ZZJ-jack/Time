use windows::core::w;
use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
use windows::Win32::System::Registry::{
    RegCloseKey, RegDeleteValueW, RegGetValueW, RegOpenKeyExW, RegSetValueExW, HKEY,
    HKEY_CURRENT_USER, KEY_SET_VALUE, REG_SZ, RRF_RT_REG_SZ,
};

const RUN_KEY: windows::core::PCWSTR =
    w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
const VALUE_NAME: windows::core::PCWSTR = w!("Time");

pub fn is_enabled() -> bool {
    unsafe {
        let mut size = 0u32;
        RegGetValueW(
            HKEY_CURRENT_USER,
            RUN_KEY,
            VALUE_NAME,
            RRF_RT_REG_SZ,
            None,
            None,
            Some(&mut size),
        ) == ERROR_SUCCESS
    }
}

pub fn set_enabled(enabled: bool) -> Result<(), String> {
    unsafe {
        if enabled {
            let exe = std::env::current_exe()
                .map_err(|error| format!("无法定位当前程序：{error}"))?;
            let command = format!("\"{}\" --tray", exe.display());
            let mut wide: Vec<u16> = command.encode_utf16().collect();
            wide.push(0);
            let bytes = std::slice::from_raw_parts(
                wide.as_ptr() as *const u8,
                wide.len() * std::mem::size_of::<u16>(),
            );

            let mut key = HKEY::default();
            let open = RegOpenKeyExW(HKEY_CURRENT_USER, RUN_KEY, 0, KEY_SET_VALUE, &mut key);
            if open != ERROR_SUCCESS {
                return Err(format!("无法打开开机启动注册表项（{}）", open.0));
            }
            let result = RegSetValueExW(key, VALUE_NAME, 0, REG_SZ, Some(bytes));
            let _ = RegCloseKey(key);
            if result != ERROR_SUCCESS {
                return Err(format!("无法写入开机启动项（{}）", result.0));
            }
        } else {
            let mut key = HKEY::default();
            let open = RegOpenKeyExW(HKEY_CURRENT_USER, RUN_KEY, 0, KEY_SET_VALUE, &mut key);
            if open != ERROR_SUCCESS {
                return Err(format!("无法打开开机启动注册表项（{}）", open.0));
            }
            let result = RegDeleteValueW(key, VALUE_NAME);
            let _ = RegCloseKey(key);
            if result != ERROR_SUCCESS && result != ERROR_FILE_NOT_FOUND {
                return Err(format!("无法移除开机启动项（{}）", result.0));
            }
        }
    }
    Ok(())
}

/// Keep the Run entry pointing at the executable that is actually running today.
/// This is only ever called when the user previously enabled autostart; default is off.
pub fn refresh_if_enabled() {
    if is_enabled() {
        let _ = set_enabled(true);
    }
}
