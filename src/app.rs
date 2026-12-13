use std::cell::RefCell;
use std::mem::size_of;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::Receiver;

use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::Foundation::{
    GetLastError, HINSTANCE, HWND, LPARAM, LRESULT, WPARAM, ERROR_ALREADY_EXISTS,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::Input::KeyboardAndMouse::SetFocus;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, FindWindowW, GetForegroundWindow, KillTimer, LoadCursorW,
    MessageBoxW, PostMessageW, PostQuitMessage, RegisterClassExW, RegisterWindowMessageW,
    SetForegroundWindow, SetTimer, IDC_ARROW, MB_ICONERROR, MB_OK, WM_CLOSE, WM_DESTROY,
    WM_ENDSESSION, WM_QUERYENDSESSION, WM_TIMER, WNDCLASSEXW, WS_EX_TOOLWINDOW, WS_POPUP,
};

use crate::clock::ClockWindow;
use crate::config::{resolve_dark, Config, ThemeMode};
use crate::gfx::trim_memory;
use crate::menu::TrayMenuWindow;
use crate::settings::SettingsWindow;
use crate::tray::TrayIcon;
use crate::update::{self, UpdateStatus};

pub const WM_APP_TRAY: u32 = windows::Win32::UI::WindowsAndMessaging::WM_APP + 1;
pub const WM_APP_ACTIVATE: u32 = windows::Win32::UI::WindowsAndMessaging::WM_APP + 2;
pub const WM_APP_SHOW_CLOCK: u32 = windows::Win32::UI::WindowsAndMessaging::WM_APP + 10;
pub const WM_APP_SHOW_SETTINGS: u32 = windows::Win32::UI::WindowsAndMessaging::WM_APP + 11;
pub const WM_APP_HIDE_CLOCK: u32 = windows::Win32::UI::WindowsAndMessaging::WM_APP + 12;
pub const WM_APP_CLOSE_SETTINGS: u32 = windows::Win32::UI::WindowsAndMessaging::WM_APP + 13;
pub const WM_APP_QUIT: u32 = windows::Win32::UI::WindowsAndMessaging::WM_APP + 14;
pub const WM_APP_SET_THEME: u32 = windows::Win32::UI::WindowsAndMessaging::WM_APP + 15;
pub const WM_APP_TOGGLE_AUTOSTART: u32 = windows::Win32::UI::WindowsAndMessaging::WM_APP + 16;
pub const WM_APP_REFRESH_THEME: u32 = windows::Win32::UI::WindowsAndMessaging::WM_APP + 17;
pub const WM_APP_CLOSE_MENU: u32 = windows::Win32::UI::WindowsAndMessaging::WM_APP + 18;
pub const WM_APP_MENU_COMMAND: u32 = windows::Win32::UI::WindowsAndMessaging::WM_APP + 19;
pub const WM_APP_CHECK_UPDATE: u32 = windows::Win32::UI::WindowsAndMessaging::WM_APP + 20;
pub const WM_APP_UPDATE_CHECKED: u32 = windows::Win32::UI::WindowsAndMessaging::WM_APP + 21;

const HOST_CLASS: PCWSTR = w!("Time.Host");
const TIMER_IDLE_TRIM: usize = 91;
const WM_LBUTTONUP_RAW: usize = 0x0202;
const WM_LBUTTONDBLCLK_RAW: usize = 0x0203;
const WM_RBUTTONUP_RAW: usize = 0x0205;
const WM_CONTEXTMENU_RAW: usize = 0x007B;
const NIN_SELECT_RAW: usize = 0x0400;
const NIN_KEYSELECT_RAW: usize = 0x0401;
static TASKBAR_CREATED: AtomicU32 = AtomicU32::new(0);
const MENU_OPEN_CLOCK: usize = 1;
const MENU_SETTINGS: usize = 2;
const MENU_QUIT: usize = 3;

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

#[derive(Clone, Copy, Default)]
pub struct LaunchArgs {
    pub show_clock: bool,
    pub show_settings: bool,
    pub theme_override: Option<ThemeMode>,
}

pub struct App {
    pub host: HWND,
    pub clock: ClockWindow,
    pub settings: Option<SettingsWindow>,
    pub tray_menu: Option<TrayMenuWindow>,
    config: Config,
    update_status: UpdateStatus,
    update_rx: Option<Receiver<UpdateStatus>>,
    dark: bool,
    tray: TrayIcon,
    taskbar_created: u32,
    quitting: bool,
    instance: HINSTANCE,
}

impl App {
    pub fn new(args: LaunchArgs) -> Result<Self, String> {
        unsafe {
            let hinst = GetModuleHandleW(None).map_err(|error| error.to_string())?;
            let instance = HINSTANCE(hinst.0);
            register_host_class(instance)?;
            let host = CreateWindowExW(
                WS_EX_TOOLWINDOW,
                HOST_CLASS,
                w!("Time Host"),
                WS_POPUP,
                0,
                0,
                0,
                0,
                None,
                None,
                instance,
                None,
            )
            .map_err(|error| format!("Create host window: {error}"))?;

            let mut config = Config::load();
            if let Some(mode) = args.theme_override {
                config.theme = mode;
            }
            let dark = resolve_dark(config.theme);
            crate::startup::refresh_if_enabled();

            let clock = ClockWindow::create(instance)?;
            let tray = TrayIcon::new(host);
            let taskbar_created = RegisterWindowMessageW(w!("TaskbarCreated"));
            TASKBAR_CREATED.store(taskbar_created, Ordering::Relaxed);

            let app = Self {
                host,
                clock,
                settings: None,
                tray_menu: None,
                config,
                update_status: UpdateStatus::Idle,
                update_rx: None,
                dark,
                tray,
                taskbar_created,
                quitting: false,
                instance,
            };
            app.schedule_idle_trim();
            Ok(app)
        }
    }

    fn schedule_idle_trim(&self) {
        unsafe {
            let _ = SetTimer(self.host, TIMER_IDLE_TRIM, 2500, None);
        }
    }

    fn pause_idle_trim(&self) {
        unsafe {
            let _ = KillTimer(self.host, TIMER_IDLE_TRIM);
        }
    }

    pub fn apply_launch_args(&mut self, args: LaunchArgs) {
        if args.show_settings {
            self.open_settings();
        } else if args.show_clock {
            self.show_clock();
        }
    }

    fn show_clock(&mut self) {
        self.pause_idle_trim();
        self.close_tray_menu(false);
        self.close_settings_internal(false);
        self.clock.show(self.dark);
    }

    fn open_settings(&mut self) {
        self.pause_idle_trim();
        self.close_tray_menu(false);
        if let Some(settings) = self.settings.as_mut() {
            settings.set_state(self.config.theme, self.dark, crate::startup::is_enabled());
            unsafe {
                let _ = SetForegroundWindow(settings.hwnd);
                let _ = SetFocus(settings.hwnd);
            }
            return;
        }

        match SettingsWindow::open(
            self.instance,
            self.config.theme,
            self.dark,
            crate::startup::is_enabled(),
            self.update_status.clone(),
        ) {
            Ok(settings) => self.settings = Some(settings),
            Err(error) => show_error(&error),
        }
    }

    fn close_settings_internal(&mut self, refocus_clock: bool) {
        let Some(mut settings) = self.settings.take() else {
            return;
        };
        settings.destroy();
        drop(settings);
        if !self.clock.is_visible() {
            self.schedule_idle_trim();
        }
        if refocus_clock && self.clock.is_visible() {
            unsafe {
                let _ = SetForegroundWindow(self.clock.hwnd);
                let _ = SetFocus(self.clock.hwnd);
            }
        } else if !self.clock.is_visible() {
            trim_memory();
        }
    }

    fn apply_theme(&mut self, mode: ThemeMode, persist: bool) {
        self.config.theme = mode;
        if persist {
            let _ = self.config.save();
        }
        let dark = resolve_dark(mode);
        if dark != self.dark {
            self.dark = dark;
            self.clock.set_dark(dark);
        }
        if let Some(settings) = self.settings.as_mut() {
            settings.set_state(mode, dark, crate::startup::is_enabled());
        }
    }

    fn toggle_autostart(&mut self) {
        let target = !crate::startup::is_enabled();
        if let Err(error) = crate::startup::set_enabled(target) {
            show_error(&error);
        }
        if let Some(settings) = self.settings.as_mut() {
            settings.set_state(
                self.config.theme,
                self.dark,
                crate::startup::is_enabled(),
            );
        }
    }

    fn refresh_system_theme(&mut self) {
        if self.config.theme != ThemeMode::System {
            return;
        }
        let dark = resolve_dark(ThemeMode::System);
        if dark != self.dark {
            self.dark = dark;
            self.clock.set_dark(dark);
            if let Some(settings) = self.settings.as_mut() {
                settings.set_state(ThemeMode::System, dark, crate::startup::is_enabled());
            }
        }
    }

    fn quit(&mut self) {
        if self.quitting {
            return;
        }
        self.quitting = true;
        self.pause_idle_trim();
        self.close_tray_menu(false);
        self.close_settings_internal(false);
        self.clock.force_hide();
        self.clock.destroy();
        self.tray.remove();
        unsafe {
            let _ = DestroyWindow(self.host);
            PostQuitMessage(0);
        }
    }

    fn handle_action(&mut self, message: u32, wparam: WPARAM, lparam: LPARAM) -> bool {
        if message != WM_APP_TRAY && message != WM_APP_REFRESH_THEME {
            crate::app::debug_log(&format!("action {message:#x} wp={} lp={}", wparam.0, lparam.0));
        }
        match message {
            WM_APP_TRAY => {
                self.handle_tray_event((lparam.0 & 0xFFFF) as usize);
                true
            }
            WM_APP_ACTIVATE => {
                if wparam.0 != 0 {
                    self.open_settings();
                } else {
                    self.show_clock();
                }
                true
            }
            WM_APP_SHOW_CLOCK => {
                self.show_clock();
                true
            }
            WM_APP_SHOW_SETTINGS => {
                self.open_settings();
                true
            }
            WM_APP_HIDE_CLOCK => {
                self.clock.begin_hide();
                if !self.clock.is_visible() {
                    self.schedule_idle_trim();
                }
                true
            }
            WM_APP_CLOSE_SETTINGS => {
                self.close_settings_internal(true);
                true
            }
            WM_APP_QUIT => {
                self.quit();
                true
            }
            WM_APP_SET_THEME => {
                if let Some(mode) = ThemeMode::from_index(wparam.0) {
                    self.apply_theme(mode, true);
                }
                true
            }
            WM_APP_TOGGLE_AUTOSTART => {
                self.toggle_autostart();
                true
            }
            WM_APP_REFRESH_THEME => {
                self.refresh_system_theme();
                true
            }
            WM_APP_CLOSE_MENU => {
                self.close_tray_menu(true);
                true
            }
            WM_APP_MENU_COMMAND => {
                self.close_tray_menu(false);
                match wparam.0 {
                    MENU_OPEN_CLOCK => self.show_clock(),
                    MENU_SETTINGS => self.open_settings(),
                    MENU_QUIT => self.quit(),
                    _ => {}
                }
                true
            }
            WM_APP_CHECK_UPDATE => {
                match &self.update_status {
                    UpdateStatus::Available { url, .. } => {
                        let url = url.clone();
                        match update::launch_installer(&url) {
                            Ok(()) => {
                                self.update_status = UpdateStatus::Updating;
                                self.sync_update_ui();
                                self.quit();
                            }
                            Err(error) => {
                                self.update_status = UpdateStatus::Error(error);
                                self.sync_update_ui();
                            }
                        }
                    }
                    UpdateStatus::Checking | UpdateStatus::Updating => {}
                    _ => {
                        self.update_status = UpdateStatus::Checking;
                        self.update_rx = Some(update::start_check(self.host));
                        self.sync_update_ui();
                    }
                }
                true
            }
            WM_APP_UPDATE_CHECKED => {
                if let Some(receiver) = self.update_rx.take() {
                    if let Ok(status) = receiver.try_recv() {
                        self.update_status = status;
                        self.sync_update_ui();
                    }
                }
                true
            }
            _ => false,
        }
    }

    fn sync_update_ui(&mut self) {
        let status = self.update_status.clone();
        if let Some(settings) = self.settings.as_mut() {
            settings.set_update_status(status);
        }
    }

    fn handle_tray_event(&mut self, event: usize) {
        crate::app::debug_log(&format!("tray event {event:#x}"));
        match event {
            WM_LBUTTONUP_RAW | WM_LBUTTONDBLCLK_RAW | NIN_SELECT_RAW | NIN_KEYSELECT_RAW => {
                self.show_clock();
            }
            WM_RBUTTONUP_RAW | WM_CONTEXTMENU_RAW => {
                self.show_tray_menu();
            }
            _ => {}
        }
    }

    fn show_tray_menu(&mut self) {
        self.pause_idle_trim();
        self.close_tray_menu(false);
        match TrayMenuWindow::open(self.dark) {
            Ok(menu) => self.tray_menu = Some(menu),
            Err(error) => {
                crate::app::debug_log(&format!("menu open failed: {error}"));
                self.open_settings();
            }
        }
    }

    fn close_tray_menu(&mut self, trim: bool) {
        let Some(mut menu) = self.tray_menu.take() else {
            return;
        };
        menu.destroy();
        drop(menu);
        if !self.clock.is_visible() && self.settings.is_none() {
            self.schedule_idle_trim();
            if trim {
                trim_memory();
            }
        }
    }
}

impl Drop for App {
    fn drop(&mut self) {
        if self.tray_menu.is_some() {
            self.close_tray_menu(false);
        }
        if self.settings.is_some() {
            self.close_settings_internal(false);
        }
        if self.clock.is_visible() {
            self.clock.force_hide();
        }
        self.clock.destroy();
        self.tray.remove();
        if !self.quitting {
            unsafe {
                let _ = DestroyWindow(self.host);
            }
        }
    }
}

fn register_host_class(instance: HINSTANCE) -> Result<(), String> {
    unsafe {
        let class = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(host_proc),
            hInstance: instance,
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            lpszClassName: HOST_CLASS,
            ..Default::default()
        };
        if RegisterClassExW(&class) == 0 {
            // Class is already registered in the same process; not an error.
        }
    }
    Ok(())
}

unsafe extern "system" fn host_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let taskbar_created = TASKBAR_CREATED.load(Ordering::Relaxed);
    if taskbar_created != 0 && msg == taskbar_created {
        crate::app::with_app(|app| app.tray.recreate());
        return LRESULT(0);
    }
    if msg == WM_APP_TRAY {
        let event = (lparam.0 & 0xFFFF) as usize;
        crate::app::with_app(|app| app.handle_tray_event(event));
        return LRESULT(0);
    }
    match msg {
        WM_CLOSE => {
            let _ = DestroyWindow(hwnd);
            LRESULT(0)
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            LRESULT(0)
        }
        WM_TIMER if wparam.0 == TIMER_IDLE_TRIM => {
            trim_memory();
            let _ = SetTimer(hwnd, TIMER_IDLE_TRIM, 2500, None);
            LRESULT(0)
        }
        WM_QUERYENDSESSION => LRESULT(1),
        WM_ENDSESSION => {
            if wparam.0 != 0 {
                PostQuitMessage(0);
            }
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

pub fn install(app: App) {
    APP.with(|slot| {
        *slot.borrow_mut() = Some(app);
    });
}

pub fn with_app<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with(|slot| {
        let mut borrowed = slot.try_borrow_mut().ok()?;
        borrowed.as_mut().map(f)
    })
}

pub fn take() {
    APP.with(|slot| {
        let _ = slot.borrow_mut().take();
    });
}

pub fn global_escape_allowed() -> bool {
    let foreground = unsafe { GetForegroundWindow() };
    with_app(|app| {
        if !app.clock.is_visible() {
            return false;
        }
        if app.settings.as_ref().is_some_and(|window| window.hwnd == foreground) {
            return false;
        }
        if app.tray_menu.as_ref().is_some_and(|window| window.hwnd == foreground) {
            return false;
        }
        true
    })
    .unwrap_or(false)
}

pub fn request_hide_clock() {
    if let Some(host) = with_app(|app| app.host) {
        unsafe {
            let _ = PostMessageW(host, WM_APP_HIDE_CLOCK, WPARAM(0), LPARAM(0));
        }
    }
}

/// Intercept app-level messages before they reach DefWindowProc. Returns true when consumed.
pub fn process_message(message: &windows::Win32::UI::WindowsAndMessaging::MSG) -> bool {
    APP.with(|slot| {
        let Ok(mut borrowed) = slot.try_borrow_mut() else {
            return false;
        };
        let Some(app) = borrowed.as_mut() else {
            return false;
        };
        if message.hwnd != app.host {
            return false;
        }
        if app.taskbar_created != 0 && message.message == app.taskbar_created {
            app.tray.recreate();
            return true;
        }
        app.handle_action(message.message, message.wParam, message.lParam)
    })
}

pub fn existing_instance() -> Option<HWND> {
    unsafe { FindWindowW(HOST_CLASS, PCWSTR::null()).ok() }
}

pub fn activate_existing(show_settings: bool) {
    if let Some(hwnd) = existing_instance() {
        unsafe {
            let _ = PostMessageW(
                hwnd,
                WM_APP_ACTIVATE,
                WPARAM(show_settings as usize),
                LPARAM(0),
            );
        }
    }
}

pub struct SingleInstance {
    _handle: windows::Win32::Foundation::HANDLE,
}

pub fn acquire_single_instance() -> (Option<SingleInstance>, bool) {
    unsafe {
        let name = HSTRING::from("Local\\Time.SingleInstance");
        match CreateMutexW(None, false, &name) {
            Ok(handle) => {
                let already = GetLastError() == ERROR_ALREADY_EXISTS;
                (Some(SingleInstance { _handle: handle }), already)
            }
            Err(_) => (None, false),
        }
    }
}

pub fn show_error(message: &str) {
    unsafe {
        let text = HSTRING::from(message);
        let caption = HSTRING::from("Time");
        let _ = MessageBoxW(HWND::default(), &text, &caption, MB_OK | MB_ICONERROR);
    }
}

pub fn debug_log(message: &str) {
    if std::env::var_os("TIME_DEBUG").is_none() {
        return;
    }
    use std::io::Write;
    let path = std::env::temp_dir().join("Time-debug.log");
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    {
        let _ = writeln!(file, "{message}");
    }
}
