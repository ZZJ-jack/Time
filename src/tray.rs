use std::mem::size_of;

use windows::core::PCWSTR;
use windows::Win32::Foundation::HWND;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW,
};
use windows::Win32::UI::WindowsAndMessaging::LoadIconW;

use crate::app::WM_APP_TRAY;

pub struct TrayIcon {
    hwnd: HWND,
    added: bool,
}

impl TrayIcon {
    pub fn new(hwnd: HWND) -> Self {
        let mut tray = Self {
            hwnd,
            added: false,
        };
        tray.add();
        tray
    }

    fn add(&mut self) {
        unsafe {
            let hinst = GetModuleHandleW(None).unwrap_or_default();
            let icon = LoadIconW(hinst, PCWSTR(1 as *const u16)).unwrap_or_default();
            let mut data = NOTIFYICONDATAW {
                cbSize: size_of::<NOTIFYICONDATAW>() as u32,
                hWnd: self.hwnd,
                uID: 1,
                uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
                uCallbackMessage: WM_APP_TRAY,
                hIcon: icon,
                ..Default::default()
            };
            let tip = "Time · 左键打开时钟 / 右键设置";
            for (slot, unit) in data.szTip.iter_mut().zip(tip.encode_utf16()) {
                *slot = unit;
            }
            self.added = Shell_NotifyIconW(NIM_ADD, &data).as_bool();
        }
    }

    pub fn remove(&mut self) {
        if !self.added {
            return;
        }
        unsafe {
            let data = NOTIFYICONDATAW {
                cbSize: size_of::<NOTIFYICONDATAW>() as u32,
                hWnd: self.hwnd,
                uID: 1,
                ..Default::default()
            };
            let _ = Shell_NotifyIconW(NIM_DELETE, &data);
        }
        self.added = false;
    }

    /// Explorer can restart without restarting Time. Re-register the icon.
    pub fn recreate(&mut self) {
        self.remove();
        self.add();
    }
}

impl Drop for TrayIcon {
    fn drop(&mut self) {
        self.remove();
    }
}
