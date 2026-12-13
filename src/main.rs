#![windows_subsystem = "windows"]

mod app;
mod clock;
mod config;
mod gfx;
mod menu;
mod settings;
mod startup;
mod tray;
mod update;

use windows::Win32::UI::HiDpi::{
    SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, GetMessageW, TranslateMessage, MSG,
};

use crate::app::{App, LaunchArgs};
use crate::config::ThemeMode;

fn main() {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }

    let args = parse_args();
    let (_instance_guard, already_running) = app::acquire_single_instance();
    if already_running {
        app::activate_existing(args.show_settings);
        return;
    }

    let app = match App::new(args) {
        Ok(app) => app,
        Err(error) => {
            app::show_error(&format!("Time 启动失败：\n{error}"));
            return;
        }
    };
    app::install(app);
    app::with_app(|app| app.apply_launch_args(args));
    gfx::trim_memory();

    let mut message = MSG::default();
    loop {
        let result = unsafe { GetMessageW(&mut message, None, 0, 0) };
        if result.0 == -1 || result.0 == 0 {
            break;
        }
        if app::process_message(&message) {
            continue;
        }
        unsafe {
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }

    app::take();
}

fn parse_args() -> LaunchArgs {
    let mut args = LaunchArgs::default();
    let mut iter = std::env::args().skip(1);
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--show" | "--clock" => args.show_clock = true,
            "--settings" => args.show_settings = true,
            "--theme" => {
                if let Some(value) = iter.next() {
                    args.theme_override = ThemeMode::parse(&value);
                }
            }
            value if value.starts_with("--theme=") => {
                args.theme_override = ThemeMode::parse(&value["--theme=".len()..]);
            }
            "--tray" => {}
            _ => {}
        }
    }
    args
}
