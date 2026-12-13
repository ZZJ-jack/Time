use std::mem::size_of;
use std::time::{Duration, Instant};

use windows::core::w;
use windows::Win32::Foundation::{BOOL, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::DirectWrite::{
    IDWriteTextFormat, DWRITE_FONT_WEIGHT_MEDIUM, DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
    DWRITE_TEXT_ALIGNMENT_LEADING,
};
use windows::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE,
    DWMWCP_ROUND,
};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, EndPaint, GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTONEAREST,
    PAINTSTRUCT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    SetFocus, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetCursorPos, LoadCursorW, PostMessageW,
    RegisterClassExW, SetCursor, SetForegroundWindow, SetWindowPos, ShowWindow, CS_DROPSHADOW,
    HWND_TOPMOST, IDC_ARROW, IDC_HAND, SW_SHOW, WM_ACTIVATE, WM_CLOSE, WM_ERASEBKGND, WM_KEYDOWN,
    WM_LBUTTONUP, WM_MOUSEMOVE, WM_PAINT, WM_SETCURSOR, WNDCLASSEXW, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_POPUP,
};

use crate::app::{WM_APP_CLOSE_MENU, WM_APP_MENU_COMMAND};
use crate::gfx::{rgb, window_dpi, Canvas, Color, Rect};

const CLASS_NAME: windows::core::PCWSTR = w!("Time.TrayMenu");
const MENU_W: f32 = 228.0;
const PAD: f32 = 8.0;
const ITEM_H: f32 = 40.0;
const SEP_H: f32 = 9.0;
const MENU_H: f32 = PAD * 2.0 + ITEM_H * 3.0 + SEP_H;
const ITEM_OPEN: usize = 1;
const ITEM_SETTINGS: usize = 2;
const ITEM_QUIT: usize = 3;
const WM_MOUSELEAVE_MSG: u32 = 0x02A3;

#[derive(Clone, Copy)]
struct Palette {
    background: Color,
    border: Color,
    divider: Color,
    text: Color,
    muted: Color,
    hover: Color,
    danger: Color,
}

fn palette(dark: bool) -> Palette {
    if dark {
        Palette {
            background: rgb(0x1A1B1F),
            border: rgb(0x303238),
            divider: rgb(0x2A2C31),
            text: rgb(0xF4F5F7),
            muted: rgb(0x9EA1A9),
            hover: rgb(0x27292F),
            danger: rgb(0xE08585),
        }
    } else {
        Palette {
            background: rgb(0xFAFAFB),
            border: rgb(0xE1E2E6),
            divider: rgb(0xECEDF0),
            text: rgb(0x18191B),
            muted: rgb(0x74767C),
            hover: rgb(0xF0F1F3),
            danger: rgb(0xB24A4A),
        }
    }
}

fn item_rect(index: usize) -> Rect {
    let y = match index {
        0 => PAD,
        1 => PAD + ITEM_H,
        2 => PAD + ITEM_H * 2.0 + SEP_H,
        _ => PAD,
    };
    Rect::new(PAD, y, MENU_W - PAD * 2.0, ITEM_H)
}

fn item_at(x: f32, y: f32) -> Option<usize> {
    for index in 0..3 {
        if item_rect(index).contains(x, y) {
            return Some(index);
        }
    }
    None
}

struct MenuSurface {
    canvas: Canvas,
    label: IDWriteTextFormat,
}

impl MenuSurface {
    fn new(hwnd: HWND) -> Result<Self, String> {
        let canvas = Canvas::new(hwnd)?;
        let label = canvas.text_format(
            "Microsoft YaHei UI",
            13.0,
            DWRITE_FONT_WEIGHT_MEDIUM,
            DWRITE_TEXT_ALIGNMENT_LEADING,
            DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
        )?;
        Ok(Self { canvas, label })
    }
}

pub struct TrayMenuWindow {
    pub hwnd: HWND,
    dark: bool,
    hovered: Option<usize>,
    surface: Option<MenuSurface>,
    opened_at: Instant,
}

impl TrayMenuWindow {
    pub fn open(dark: bool) -> Result<Self, String> {
        unsafe {
            let instance: HINSTANCE = GetModuleHandleW(None)
                .map_err(|error| error.to_string())?
                .into();
            let class = WNDCLASSEXW {
                cbSize: size_of::<WNDCLASSEXW>() as u32,
                style: CS_DROPSHADOW,
                lpfnWndProc: Some(menu_proc),
                hInstance: instance,
                hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
                lpszClassName: CLASS_NAME,
                ..Default::default()
            };
            let _ = RegisterClassExW(&class);

            let hwnd = CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
                CLASS_NAME,
                w!("Time"),
                WS_POPUP,
                0,
                0,
                1,
                1,
                None,
                None,
                instance,
                None,
            )
            .map_err(|error| format!("Create tray menu: {error}"))?;

            let mut cursor = POINT::default();
            let _ = GetCursorPos(&mut cursor);
            let monitor = MonitorFromPoint(cursor, MONITOR_DEFAULTTONEAREST);
            let mut info = MONITORINFO {
                cbSize: size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            let work = if GetMonitorInfoW(monitor, &mut info).as_bool() {
                info.rcWork
            } else {
                RECT {
                    left: 0,
                    top: 0,
                    right: 1920,
                    bottom: 1080,
                }
            };

            let dpi = window_dpi(hwnd).max(96.0);
            let width = (MENU_W * dpi / 96.0).round() as i32;
            let height = (MENU_H * dpi / 96.0).round() as i32;
            let mut x = cursor.x - width + (10.0 * dpi / 96.0) as i32;
            let mut y = cursor.y - height - (8.0 * dpi / 96.0) as i32;
            x = x.clamp(work.left + 8, (work.right - width - 8).max(work.left + 8));
            if y < work.top + 8 {
                y = cursor.y + (8.0 * dpi / 96.0) as i32;
            }
            y = y.clamp(work.top + 8, (work.bottom - height - 8).max(work.top + 8));
            let _ = SetWindowPos(hwnd, HWND_TOPMOST, x, y, width, height, Default::default());

            apply_dwm(hwnd, dark);
            let _ = ShowWindow(hwnd, SW_SHOW);
            let _ = SetForegroundWindow(hwnd);
            let _ = SetFocus(hwnd);

            let mut menu = Self {
                hwnd,
                dark,
                hovered: None,
                surface: None,
                opened_at: Instant::now(),
            };
            menu.render();
            Ok(menu)
        }
    }

    pub fn destroy(&mut self) {
        if !self.hwnd.is_invalid() {
            unsafe {
                let _ = DestroyWindow(self.hwnd);
            }
            self.hwnd = HWND::default();
            self.surface = None;
        }
    }

    fn render(&mut self) {
        if self.surface.is_none() {
            match MenuSurface::new(self.hwnd) {
                Ok(surface) => self.surface = Some(surface),
                Err(_) => return,
            }
        }
        let Some(surface) = self.surface.as_ref() else {
            return;
        };
        let palette = palette(self.dark);
        let hovered = self.hovered;

        surface.canvas.begin();
        surface.canvas.clear(palette.background);
        surface.canvas.stroke_round_rect(
            Rect::new(0.5, 0.5, MENU_W - 1.0, MENU_H - 1.0),
            12.0,
            1.0,
            palette.border,
        );

        for (index, label) in [(0usize, "打开时钟"), (1usize, "设置..."), (2usize, "退出 Time")] {
            let row = item_rect(index);
            if hovered == Some(index) {
                surface
                    .canvas
                    .fill_round_rect(Rect::new(row.x, row.y + 2.0, row.w, row.h - 4.0), 8.0, palette.hover);
            }
            let icon_color = if index == 2 {
                palette.danger
            } else if hovered == Some(index) {
                palette.text
            } else {
                palette.muted
            };
            draw_icon(&surface.canvas, index, row.x + 19.0, row.y + ITEM_H * 0.5, icon_color);
            surface.canvas.draw_text(
                label,
                &surface.label,
                Rect::new(row.x + 35.0, row.y, row.w - 35.0, row.h),
                if index == 2 { palette.danger } else { palette.text },
            );
        }

        let sep_y = PAD + ITEM_H * 2.0 + SEP_H * 0.5;
        surface
            .canvas
            .fill_rect(Rect::new(PAD + 8.0, sep_y, MENU_W - PAD * 2.0 - 16.0, 1.0), palette.divider);

        let _ = surface.canvas.end();
    }

    fn on_mouse_move(&mut self, x: f32, y: f32) {
        let hovered = item_at(x, y);
        if hovered != self.hovered {
            self.hovered = hovered;
            self.render();
        }
        unsafe {
            let cursor = if hovered.is_some() { IDC_HAND } else { IDC_ARROW };
            let _ = SetCursor(LoadCursorW(None, cursor).unwrap_or_default());
        }
    }
}

fn draw_icon(canvas: &Canvas, index: usize, cx: f32, cy: f32, color: Color) {
    match index {
        0 => {
            canvas.stroke_circle(cx, cy, 7.0, 1.35, color);
            canvas.line(cx, cy, cx, cy - 4.0, 1.35, color);
            canvas.line(cx, cy, cx + 3.2, cy, 1.35, color);
        }
        1 => {
            canvas.stroke_circle(cx, cy, 5.2, 1.35, color);
            for step in 0..6 {
                let angle = step as f32 * std::f32::consts::TAU / 6.0;
                let (sin, cos) = angle.sin_cos();
                canvas.line(cx + cos * 6.5, cy + sin * 6.5, cx + cos * 8.2, cy + sin * 8.2, 1.35, color);
            }
        }
        _ => {
            // Power: a ring with a gap at 12 o'clock plus the vertical stem.
            let segments = 22;
            for step in 0..segments {
                let angle = -std::f32::consts::FRAC_PI_2
                    + 0.48
                    + step as f32 * (std::f32::consts::TAU - 0.96) / segments as f32;
                let next = angle + (std::f32::consts::TAU - 0.96) / segments as f32;
                let (sin1, cos1) = angle.sin_cos();
                let (sin2, cos2) = next.sin_cos();
                canvas.line(
                    cx + cos1 * 7.0,
                    cy + sin1 * 7.0,
                    cx + cos2 * 7.0,
                    cy + sin2 * 7.0,
                    1.35,
                    color,
                );
            }
            canvas.line(cx, cy - 9.0, cx, cy - 2.0, 1.5, color);
        }
    }
}

fn apply_dwm(hwnd: HWND, dark: bool) {
    unsafe {
        let value = BOOL(if dark { 1 } else { 0 });
        if DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            &value as *const _ as *const _,
            size_of::<BOOL>() as u32,
        )
        .is_err()
        {
            let _ = DwmSetWindowAttribute(
                hwnd,
                windows::Win32::Graphics::Dwm::DWMWINDOWATTRIBUTE(19),
                &value as *const _ as *const _,
                size_of::<BOOL>() as u32,
            );
        }
        let corner = DWMWCP_ROUND;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            &corner as *const _ as *const _,
            size_of_val(&corner) as u32,
        );
    }
}

fn post(host: HWND, message: u32, value: usize) {
    unsafe {
        let _ = PostMessageW(host, message, WPARAM(value), LPARAM(0));
    }
}

unsafe extern "system" fn menu_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_PAINT => {
            let mut paint = PAINTSTRUCT::default();
            unsafe {
                let _ = BeginPaint(hwnd, &mut paint);
            }
            crate::app::with_app(|app| {
                if let Some(menu) = app.tray_menu.as_mut() {
                    menu.render();
                }
            });
            unsafe {
                let _ = EndPaint(hwnd, &paint);
            }
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            let px = (lparam.0 & 0xFFFF) as i16 as i32;
            let py = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            crate::app::with_app(|app| {
                let Some(menu) = app.tray_menu.as_mut() else {
                    return;
                };
                let dpi = window_dpi(hwnd).max(96.0);
                let x = px as f32 * 96.0 / dpi;
                let y = py as f32 * 96.0 / dpi;
                menu.on_mouse_move(x, y);
                let mut track = TRACKMOUSEEVENT {
                    cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                };
                let _ = TrackMouseEvent(&mut track);
            });
            LRESULT(0)
        }
        WM_MOUSELEAVE_MSG => {
            crate::app::with_app(|app| {
                if let Some(menu) = app.tray_menu.as_mut() {
                    if menu.hovered.take().is_some() {
                        menu.render();
                    }
                }
            });
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let px = (lparam.0 & 0xFFFF) as i16 as i32;
            let py = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            let mut command = None;
            let mut host = HWND::default();
            crate::app::with_app(|app| {
                host = app.host;
                if app.tray_menu.is_none() {
                    return;
                }
                let dpi = window_dpi(hwnd).max(96.0);
                let x = px as f32 * 96.0 / dpi;
                let y = py as f32 * 96.0 / dpi;
                command = item_at(x, y).map(|index| match index {
                    0 => ITEM_OPEN,
                    1 => ITEM_SETTINGS,
                    _ => ITEM_QUIT,
                });
            });
            if let Some(command) = command {
                post(host, WM_APP_MENU_COMMAND, command);
            }
            LRESULT(0)
        }
        WM_KEYDOWN => {
            if wparam.0 == 0x1B {
                if let Some(host) = crate::app::with_app(|app| app.host) {
                    post(host, WM_APP_CLOSE_MENU, 0);
                }
            }
            LRESULT(0)
        }
        WM_ACTIVATE => {
            if (wparam.0 & 0xFFFF) == 0 {
                let should_close = crate::app::with_app(|app| {
                    app.tray_menu
                        .as_ref()
                        .map(|menu| menu.opened_at.elapsed() > Duration::from_millis(220))
                        .unwrap_or(false)
                })
                .unwrap_or(false);
                if should_close {
                    if let Some(host) = crate::app::with_app(|app| app.host) {
                        post(host, WM_APP_CLOSE_MENU, 0);
                    }
                }
            }
            LRESULT(0)
        }
        WM_CLOSE => {
            if let Some(host) = crate::app::with_app(|app| app.host) {
                post(host, WM_APP_CLOSE_MENU, 0);
            }
            LRESULT(0)
        }
        WM_ERASEBKGND => LRESULT(1),
        WM_SETCURSOR => LRESULT(1),
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}
