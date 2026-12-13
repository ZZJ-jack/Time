use std::mem::size_of;

use windows::core::w;
use windows::Win32::Foundation::{BOOL, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::DirectWrite::{
    IDWriteTextFormat, DWRITE_FONT_WEIGHT_BOLD, DWRITE_FONT_WEIGHT_MEDIUM,
    DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
    DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_LEADING,
};
use windows::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE,
    DWMWCP_ROUND,
};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, EndPaint, GetMonitorInfoW, MonitorFromPoint, ScreenToClient,
    MONITORINFO, MONITOR_DEFAULTTONEAREST, PAINTSTRUCT,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    ReleaseCapture, SetFocus, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetCursorPos, LoadCursorW, PostMessageW,
    RegisterClassExW, SendMessageW, SetCursor, SetForegroundWindow, SetWindowPos, ShowWindow,
    CS_DROPSHADOW, HTCAPTION, HTCLIENT, HWND_TOPMOST, IDC_ARROW, IDC_HAND, SW_SHOW, WM_ACTIVATE,
    WM_CLOSE, WM_DPICHANGED, WM_ERASEBKGND, WM_KEYDOWN, WM_LBUTTONDOWN, WM_MOUSEMOVE,
    WM_NCHITTEST, WM_NCLBUTTONDOWN, WM_PAINT, WM_SETCURSOR, WM_SETTINGCHANGE, WNDCLASSEXW,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

use crate::config::ThemeMode;
use crate::update::UpdateStatus;
use crate::gfx::{rgb, window_dpi, Canvas, Color, Rect};

pub const CLASS_NAME: windows::core::PCWSTR = w!("Time.Settings");
pub const WINDOW_W: f32 = 440.0;
pub const WINDOW_H: f32 = 508.0;

const MARGIN: f32 = 28.0;
const TILE_TOP: f32 = 110.0;
const TILE_H: f32 = 116.0;
const TILE_GAP: f32 = 12.0;
const ROW_TOP: f32 = 272.0;
const ROW_H: f32 = 64.0;
const UPDATE_TOP: f32 = 364.0;
const FOOTER_Y: f32 = 448.0;
const WM_MOUSELEAVE_MSG: u32 = 0x02A3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Hot {
    Close,
    Theme(usize),
    Startup,
    Update,
    Quit,
}

#[derive(Clone, Copy)]
struct Palette {
    background: Color,
    border: Color,
    divider: Color,
    text: Color,
    muted: Color,
    faint: Color,
    hover: Color,
    accent: Color,
    toggle_off: Color,
    knob: Color,
    danger: Color,
}

fn palette(dark: bool) -> Palette {
    if dark {
        Palette {
            background: rgb(0x151619),
            border: rgb(0x2B2D33),
            divider: rgb(0x27292F),
            text: rgb(0xF4F5F7),
            muted: rgb(0x9EA1A9),
            faint: rgb(0x6F727A),
            hover: rgb(0x24262C),
            accent: rgb(0xF4F5F7),
            toggle_off: rgb(0x393C43),
            knob: rgb(0xF4F5F7),
            danger: rgb(0xE08585),
        }
    } else {
        Palette {
            background: rgb(0xF7F7F8),
            border: rgb(0xE3E4E8),
            divider: rgb(0xEBECEF),
            text: rgb(0x18191B),
            muted: rgb(0x72747A),
            faint: rgb(0x9A9CA3),
            hover: rgb(0xF0F1F3),
            accent: rgb(0x18191B),
            toggle_off: rgb(0xE2E3E7),
            knob: rgb(0xFFFFFF),
            danger: rgb(0xB24A4A),
        }
    }
}

struct Layout {
    close: Rect,
    themes: [Rect; 3],
    startup: Rect,
    update: Rect,
    quit: Rect,
}

fn layout() -> Layout {
    let tile_w = (WINDOW_W - MARGIN * 2.0 - TILE_GAP * 2.0) / 3.0;
    Layout {
        close: Rect::new(WINDOW_W - MARGIN - 30.0, MARGIN - 2.0, 30.0, 30.0),
        themes: [
            Rect::new(MARGIN, TILE_TOP, tile_w, TILE_H),
            Rect::new(MARGIN + tile_w + TILE_GAP, TILE_TOP, tile_w, TILE_H),
            Rect::new(MARGIN + (tile_w + TILE_GAP) * 2.0, TILE_TOP, tile_w, TILE_H),
        ],
        startup: Rect::new(MARGIN, ROW_TOP, WINDOW_W - MARGIN * 2.0, ROW_H),
        update: Rect::new(MARGIN, UPDATE_TOP, WINDOW_W - MARGIN * 2.0, ROW_H),
        quit: Rect::new(MARGIN - 8.0, FOOTER_Y + 10.0, 102.0, 34.0),
    }
}

struct SettingsSurface {
    canvas: Canvas,
    brand: IDWriteTextFormat,
    caption: IDWriteTextFormat,
    section: IDWriteTextFormat,
    option: IDWriteTextFormat,
    row_title: IDWriteTextFormat,
    row_sub: IDWriteTextFormat,
    quit: IDWriteTextFormat,
    version: IDWriteTextFormat,
}

impl SettingsSurface {
    fn new(hwnd: HWND) -> Result<Self, String> {
        let canvas = Canvas::new(hwnd)?;
        let brand = canvas.text_format(
            "Segoe UI",
            22.0,
            DWRITE_FONT_WEIGHT_BOLD,
            DWRITE_TEXT_ALIGNMENT_LEADING,
            DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
        )?;
        let caption = canvas.text_format(
            "Microsoft YaHei UI",
            12.0,
            DWRITE_FONT_WEIGHT_NORMAL,
            DWRITE_TEXT_ALIGNMENT_LEADING,
            DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
        )?;
        let section = canvas.text_format(
            "Microsoft YaHei UI",
            12.0,
            DWRITE_FONT_WEIGHT_SEMI_BOLD,
            DWRITE_TEXT_ALIGNMENT_LEADING,
            DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
        )?;
        let option = canvas.text_format(
            "Microsoft YaHei UI",
            13.0,
            DWRITE_FONT_WEIGHT_MEDIUM,
            DWRITE_TEXT_ALIGNMENT_CENTER,
            DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
        )?;
        let row_title = canvas.text_format(
            "Microsoft YaHei UI",
            14.0,
            DWRITE_FONT_WEIGHT_SEMI_BOLD,
            DWRITE_TEXT_ALIGNMENT_LEADING,
            DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
        )?;
        let row_sub = canvas.text_format(
            "Microsoft YaHei UI",
            11.0,
            DWRITE_FONT_WEIGHT_NORMAL,
            DWRITE_TEXT_ALIGNMENT_LEADING,
            DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
        )?;
        let quit = canvas.text_format(
            "Microsoft YaHei UI",
            13.0,
            DWRITE_FONT_WEIGHT_MEDIUM,
            DWRITE_TEXT_ALIGNMENT_CENTER,
            DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
        )?;
        let version = canvas.text_format(
            "Segoe UI",
            11.0,
            DWRITE_FONT_WEIGHT_NORMAL,
            DWRITE_TEXT_ALIGNMENT_CENTER,
            DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
        )?;
        Ok(Self {
            canvas,
            brand,
            caption,
            section,
            option,
            row_title,
            row_sub,
            quit,
            version,
        })
    }
}

pub struct SettingsWindow {
    pub hwnd: HWND,
    mode: ThemeMode,
    dark: bool,
    autostart: bool,
    hover: Option<Hot>,
    update_status: UpdateStatus,
    tracking_leave: bool,
    surface: Option<SettingsSurface>,
}

impl SettingsWindow {
    pub fn open(
        instance: HINSTANCE,
        mode: ThemeMode,
        dark: bool,
        autostart: bool,
        update_status: UpdateStatus,
    ) -> Result<Self, String> {
        unsafe {
            let class = WNDCLASSEXW {
                cbSize: size_of::<WNDCLASSEXW>() as u32,
                style: CS_DROPSHADOW,
                lpfnWndProc: Some(settings_proc),
                hInstance: instance,
                hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
                lpszClassName: CLASS_NAME,
                ..Default::default()
            };
            let _ = RegisterClassExW(&class);

            let hwnd = CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
                CLASS_NAME,
                w!("Time 设置"),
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
            .map_err(|error| format!("Create settings window: {error}"))?;

            let mut dpi = window_dpi(hwnd);
            let (_monitor, work) = monitor_work_area();
            let mut width = (WINDOW_W * dpi / 96.0).round() as i32;
            let mut height = (WINDOW_H * dpi / 96.0).round() as i32;
            let mut x = work.left + ((work.right - work.left) - width) / 2;
            let mut y = work.top + ((work.bottom - work.top) - height) / 2;
            let _ = SetWindowPos(hwnd, HWND_TOPMOST, x, y, width, height, Default::default());

            dpi = window_dpi(hwnd);
            width = (WINDOW_W * dpi / 96.0).round() as i32;
            height = (WINDOW_H * dpi / 96.0).round() as i32;
            x = work.left + ((work.right - work.left) - width) / 2;
            y = work.top + ((work.bottom - work.top) - height) / 2;
            let _ = SetWindowPos(hwnd, HWND_TOPMOST, x, y, width, height, Default::default());

            apply_dwm(hwnd, dark);
            let _ = ShowWindow(hwnd, SW_SHOW);
            let _ = SetForegroundWindow(hwnd);
            let _ = SetFocus(hwnd);

            let mut window = Self {
                hwnd,
                mode,
                dark,
                autostart,
                hover: None,
                update_status,
                tracking_leave: false,
                surface: None,
            };
            window.render();
            Ok(window)
        }
    }

    pub fn set_state(&mut self, mode: ThemeMode, dark: bool, autostart: bool) {
        let theme_changed = self.dark != dark;
        self.mode = mode;
        self.dark = dark;
        self.autostart = autostart;
        if theme_changed {
            apply_dwm(self.hwnd, dark);
        }
        self.render();
    }

    pub fn set_update_status(&mut self, status: UpdateStatus) {
        self.update_status = status;
        self.render();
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
            match SettingsSurface::new(self.hwnd) {
                Ok(surface) => self.surface = Some(surface),
                Err(_) => return,
            }
        }
        let Some(surface) = self.surface.as_ref() else {
            return;
        };
        let palette = palette(self.dark);
        let layout = layout();
        let hover = self.hover;
        let autostart = self.autostart;
        let mode = self.mode;

        surface.canvas.begin();
        surface.canvas.clear(palette.background);
        surface.canvas.stroke_round_rect(
            Rect::new(0.5, 0.5, WINDOW_W - 1.0, WINDOW_H - 1.0),
            10.0,
            1.0,
            palette.border,
        );

        draw_logo(&surface.canvas, Rect::new(MARGIN, 27.0, 26.0, 26.0), palette);
        surface.canvas.draw_text(
            "Time",
            &surface.brand,
            Rect::new(MARGIN + 38.0, 20.0, 120.0, 40.0),
            palette.text,
        );
        surface.canvas.draw_text(
            "设置",
            &surface.caption,
            Rect::new(MARGIN + 104.0, 28.0, 80.0, 24.0),
            palette.muted,
        );
        surface
            .canvas
            .fill_circle(MARGIN + 100.0, 41.0, 2.2, rgb(0xFF5A36));

        if hover == Some(Hot::Close) {
            surface
                .canvas
                .fill_circle(layout.close.x + 15.0, layout.close.y + 15.0, 15.0, palette.hover);
        }
        let close_color = if hover == Some(Hot::Close) {
            palette.text
        } else {
            palette.muted
        };
        let cx = layout.close.x + 15.0;
        let cy = layout.close.y + 15.0;
        surface.canvas.line(cx - 4.5, cy - 4.5, cx + 4.5, cy + 4.5, 1.4, close_color);
        surface.canvas.line(cx + 4.5, cy - 4.5, cx - 4.5, cy + 4.5, 1.4, close_color);

        surface.canvas.draw_text(
            "外观",
            &surface.section,
            Rect::new(MARGIN, 84.0, 120.0, 22.0),
            palette.muted,
        );

        for (index, tile) in layout.themes.iter().copied().enumerate() {
            let candidate = ThemeMode::from_index(index).unwrap_or(ThemeMode::System);
            draw_theme_tile(
                &surface.canvas,
                tile,
                index,
                candidate == mode,
                hover == Some(Hot::Theme(index)),
                candidate,
                &surface.option,
                &palette,
            );
        }

        surface.canvas.draw_text(
            "通用",
            &surface.section,
            Rect::new(MARGIN, 244.0, 120.0, 22.0),
            palette.muted,
        );

        let row = layout.startup;
        if hover == Some(Hot::Startup) {
            surface
                .canvas
                .fill_round_rect(Rect::new(row.x, row.y, row.w, row.h), 14.0, palette.hover);
        }
        surface.canvas.stroke_round_rect(
            Rect::new(row.x + 0.5, row.y + 0.5, row.w - 1.0, row.h - 1.0),
            14.0,
            1.0,
            palette.border,
        );
        surface.canvas.draw_text(
            "开机自启",
            &surface.row_title,
            Rect::new(row.x + 18.0, row.y + 11.0, 220.0, 22.0),
            palette.text,
        );
        surface.canvas.draw_text(
            if autostart {
                "已随 Windows 自动启动"
            } else {
                "登录 Windows 后静默驻留托盘"
            },
            &surface.row_sub,
            Rect::new(row.x + 18.0, row.y + 34.0, 280.0, 20.0),
            palette.muted,
        );
        draw_switch(
            &surface.canvas,
            Rect::new(row.x + row.w - 62.0, row.y + 19.0, 44.0, 26.0),
            autostart,
            hover == Some(Hot::Startup),
            &palette,
        );

        surface.canvas.draw_text(
            "更新",
            &surface.section,
            Rect::new(MARGIN, 340.0, 120.0, 22.0),
            palette.muted,
        );

        let update_row = layout.update;
        if hover == Some(Hot::Update) {
            surface.canvas.fill_round_rect(
                Rect::new(update_row.x, update_row.y, update_row.w, update_row.h),
                14.0,
                palette.hover,
            );
        }
        surface.canvas.stroke_round_rect(
            Rect::new(
                update_row.x + 0.5,
                update_row.y + 0.5,
                update_row.w - 1.0,
                update_row.h - 1.0,
            ),
            14.0,
            1.0,
            palette.border,
        );
        surface.canvas.draw_text(
            "软件更新",
            &surface.row_title,
            Rect::new(update_row.x + 18.0, update_row.y + 11.0, 180.0, 22.0),
            palette.text,
        );
        surface.canvas.draw_text(
            &self.update_status.subtitle(),
            &surface.row_sub,
            Rect::new(update_row.x + 18.0, update_row.y + 34.0, 250.0, 20.0),
            palette.muted,
        );
        let button = Rect::new(
            update_row.x + update_row.w - 18.0 - 100.0,
            update_row.y + 17.0,
            100.0,
            30.0,
        );
        let busy = self.update_status.busy();
        let button_bg = if busy {
            palette.divider
        } else {
            palette.accent
        };
        surface.canvas.fill_round_rect(button, 9.0, button_bg);
        surface.canvas.draw_text(
            self.update_status.button(),
            &surface.option,
            button,
            if busy { palette.muted } else { palette.background },
        );

        surface.canvas.fill_rect(
            Rect::new(MARGIN, FOOTER_Y, WINDOW_W - MARGIN * 2.0, 1.0),
            palette.divider,
        );

        if hover == Some(Hot::Quit) {
            surface.canvas.fill_round_rect(layout.quit, 9.0, palette.hover);
        }
        surface.canvas.draw_text(
            "退出 Time",
            &surface.quit,
            Rect::new(layout.quit.x, layout.quit.y, layout.quit.w, layout.quit.h),
            palette.danger,
        );

        surface.canvas.draw_text(
            concat!("Time ", env!("CARGO_PKG_VERSION")),
            &surface.version,
            Rect::new(WINDOW_W - MARGIN - 110.0, FOOTER_Y + 16.0, 110.0, 22.0),
            palette.faint,
        );

        let _ = surface.canvas.end();
    }

    fn hit(&self, x: f32, y: f32) -> Option<Hot> {
        let layout = layout();
        if layout.close.contains(x, y) {
            return Some(Hot::Close);
        }
        for (index, tile) in layout.themes.iter().enumerate() {
            if tile.contains(x, y) {
                return Some(Hot::Theme(index));
            }
        }
        if layout.startup.contains(x, y) {
            return Some(Hot::Startup);
        }
        if layout.update.contains(x, y) {
            return Some(Hot::Update);
        }
        if layout.quit.contains(x, y) {
            return Some(Hot::Quit);
        }
        None
    }
}

fn draw_logo(canvas: &Canvas, rect: Rect, _palette: Palette) {
    // The app mark is constant across themes: ink tile, two paper cards, one signal card.
    let tile = rgb(0x18191B);
    let paper = rgb(0xF2F3F5);
    let signal = rgb(0xFF5A36);
    canvas.fill_round_rect(rect, 7.0, tile);
    canvas.stroke_round_rect(
        Rect::new(rect.x + 0.5, rect.y + 0.5, rect.w - 1.0, rect.h - 1.0),
        6.5,
        1.0,
        rgb(0x303237),
    );
    let card_w = 3.0;
    let gap = 2.0;
    let total = card_w * 3.0 + gap * 2.0;
    let start = rect.x + (rect.w - total) * 0.5;
    let card_h = 10.0;
    for index in 0..3 {
        canvas.fill_round_rect(
            Rect::new(
                start + index as f32 * (card_w + gap),
                rect.y + (rect.h - card_h) * 0.5,
                card_w,
                card_h,
            ),
            1.2,
            if index == 2 { signal } else { paper },
        );
    }
}

fn draw_switch(canvas: &Canvas, rect: Rect, on: bool, hot: bool, palette: &Palette) {
    let track = if on {
        rgb(0xFF5A36)
    } else if hot {
        palette.divider
    } else {
        palette.toggle_off
    };
    canvas.fill_round_rect(rect, rect.h * 0.5, track);
    let knob = 20.0;
    let x = if on {
        rect.x + rect.w - knob - 3.0
    } else {
        rect.x + 3.0
    };
    let knob_color = if on { rgb(0xFFFFFF) } else { palette.knob };
    canvas.fill_circle(x + knob * 0.5, rect.y + rect.h * 0.5, knob * 0.5, knob_color);
}

fn draw_theme_tile(
    canvas: &Canvas,
    tile: Rect,
    index: usize,
    selected: bool,
    hot: bool,
    _mode: ThemeMode,
    option_format: &IDWriteTextFormat,
    palette: &Palette,
) {
    let palette = *palette;
    if selected || hot {
        canvas.fill_round_rect(tile, 14.0, palette.hover);
    }
    canvas.stroke_round_rect(
        Rect::new(tile.x + 0.5, tile.y + 0.5, tile.w - 1.0, tile.h - 1.0),
        14.0,
        if selected { 2.0 } else { 1.0 },
        if selected { palette.accent } else { palette.border },
    );

    let preview = Rect::new(tile.x + 14.0, tile.y + 14.0, tile.w - 28.0, 42.0);
    if index == 0 {
        let split = preview.x + preview.w * 0.5;
        canvas.push_clip(Rect::new(preview.x, preview.y, preview.w * 0.5, preview.h));
        draw_preview_background(canvas, preview, false);
        draw_preview_cards(canvas, preview, false);
        canvas.pop_clip();
        canvas.push_clip(Rect::new(split, preview.y, preview.w * 0.5, preview.h));
        draw_preview_background(canvas, preview, true);
        draw_preview_cards(canvas, preview, true);
        canvas.pop_clip();
        canvas.fill_rect(Rect::new(split - 0.5, preview.y, 1.0, preview.h), rgb(0x8A8D94));
    } else {
        draw_preview_background(canvas, preview, index == 2);
        draw_preview_cards(canvas, preview, index == 2);
    }
    canvas.stroke_round_rect(preview, 8.0, 1.0, palette.border);

    let labels = ["跟随系统", "浅色", "深色"];
    canvas.draw_text(
        labels[index],
        option_format,
        Rect::new(tile.x, tile.y + 72.0, tile.w, 26.0),
        if selected { palette.text } else { palette.muted },
    );
}

fn draw_preview_background(canvas: &Canvas, rect: Rect, dark: bool) {
    canvas.fill_round_rect(
        rect,
        8.0,
        if dark {
            rgb(0x0B0C0E)
        } else {
            rgb(0xF2F3F5)
        },
    );
}

fn draw_preview_cards(canvas: &Canvas, rect: Rect, dark: bool) {
    let card = 15.0;
    let gap = 4.0;
    let total = card * 3.0 + gap * 2.0;
    let left = rect.x + (rect.w - total) * 0.5;
    let top = rect.y + (rect.h - card) * 0.5;
    let color = if dark {
        rgb(0x1D2024)
    } else {
        rgb(0xFFFFFF)
    };
    for index in 0..3 {
        canvas.fill_round_rect(
            Rect::new(left + index as f32 * (card + gap), top, card, card),
            3.0,
            color,
        );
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

fn monitor_work_area() -> (windows::Win32::Graphics::Gdi::HMONITOR, RECT) {
    unsafe {
        let mut point = POINT::default();
        let monitor = if GetCursorPos(&mut point).is_ok() {
            MonitorFromPoint(point, MONITOR_DEFAULTTONEAREST)
        } else {
            MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTONEAREST)
        };
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if GetMonitorInfoW(monitor, &mut info).as_bool() {
            (monitor, info.rcWork)
        } else {
            (
                monitor,
                RECT {
                    left: 0,
                    top: 0,
                    right: 1920,
                    bottom: 1080,
                },
            )
        }
    }
}

fn point_to_dip(hwnd: HWND, x: i32, y: i32) -> (f32, f32) {
    let dpi = window_dpi(hwnd).max(96.0);
    (x as f32 * 96.0 / dpi, y as f32 * 96.0 / dpi)
}

fn post_action(host: HWND, message: u32, value: usize) {
    unsafe {
        let _ = PostMessageW(host, message, WPARAM(value), LPARAM(0));
    }
}

unsafe extern "system" fn settings_proc(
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
                if let Some(settings) = app.settings.as_mut() {
                    settings.render();
                }
            });
            unsafe {
                let _ = EndPaint(hwnd, &paint);
            }
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            let x = (lparam.0 & 0xFFFF) as i16 as i32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            let (dx, dy) = point_to_dip(hwnd, x, y);
            crate::app::with_app(|app| {
                if let Some(settings) = app.settings.as_mut() {
                    let hot = settings.hit(dx, dy);
                    if settings.hover != hot {
                        settings.hover = hot;
                        settings.render();
                    }
                    if !settings.tracking_leave {
                        settings.tracking_leave = true;
                        let mut track = TRACKMOUSEEVENT {
                            cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                            dwFlags: TME_LEAVE,
                            hwndTrack: hwnd,
                            dwHoverTime: 0,
                        };
                        let _ = TrackMouseEvent(&mut track);
                    }
                    let cursor = if hot.is_some() { IDC_HAND } else { IDC_ARROW };
                    let _ = SetCursor(LoadCursorW(None, cursor).unwrap_or_default());
                }
            });
            LRESULT(0)
        }
        WM_MOUSELEAVE_MSG => {
            crate::app::with_app(|app| {
                if let Some(settings) = app.settings.as_mut() {
                    settings.tracking_leave = false;
                    if settings.hover.is_some() {
                        settings.hover = None;
                        settings.render();
                    }
                }
            });
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let x = (lparam.0 & 0xFFFF) as i16 as i32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            let (dx, dy) = point_to_dip(hwnd, x, y);
            let mut drag = false;
            let mut action: Option<(u32, usize)> = None;
            crate::app::with_app(|app| {
                if let Some(settings) = app.settings.as_mut() {
                    match settings.hit(dx, dy) {
                        Some(Hot::Close) => action = Some((crate::app::WM_APP_CLOSE_SETTINGS, 0)),
                        Some(Hot::Theme(index)) => {
                            action = Some((crate::app::WM_APP_SET_THEME, index))
                        }
                        Some(Hot::Startup) => {
                            action = Some((crate::app::WM_APP_TOGGLE_AUTOSTART, 0))
                        }
                        Some(Hot::Update) => {
                            action = Some((crate::app::WM_APP_CHECK_UPDATE, 0))
                        }
                        Some(Hot::Quit) => action = Some((crate::app::WM_APP_QUIT, 0)),
                        None => drag = dy < 86.0,
                    }
                }
            });
            if let Some((message, value)) = action {
                if let Some(host) = crate::app::with_app(|app| app.host) {
                    post_action(host, message, value);
                }
            } else if drag {
                unsafe {
                    let _ = ReleaseCapture();
                    let _ = SendMessageW(
                        hwnd,
                        WM_NCLBUTTONDOWN,
                        WPARAM(HTCAPTION as usize),
                        LPARAM(0),
                    );
                }
            }
            LRESULT(0)
        }
        WM_KEYDOWN => {
            if wparam.0 == 0x1B {
                if let Some(host) = crate::app::with_app(|app| app.host) {
                    post_action(host, crate::app::WM_APP_CLOSE_SETTINGS, 0);
                }
            }
            LRESULT(0)
        }
        WM_CLOSE => {
            if let Some(host) = crate::app::with_app(|app| app.host) {
                post_action(host, crate::app::WM_APP_CLOSE_SETTINGS, 0);
            }
            LRESULT(0)
        }
        WM_NCHITTEST => {
            let x = (lparam.0 & 0xFFFF) as i16 as i32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            let mut point = POINT { x, y };
            unsafe {
                let _ = ScreenToClient(hwnd, &mut point);
            }
            let (dx, dy) = point_to_dip(hwnd, point.x, point.y);
            if layout().close.contains(dx, dy) {
                return LRESULT(HTCLIENT as isize);
            }
            if dy < 86.0 {
                return LRESULT(HTCAPTION as isize);
            }
            LRESULT(HTCLIENT as isize)
        }
        WM_SETCURSOR => unsafe {
            let _ = SetCursor(LoadCursorW(None, IDC_ARROW).unwrap_or_default());
            DefWindowProcW(hwnd, msg, wparam, lparam)
        },
        WM_ERASEBKGND => LRESULT(1),
        WM_DPICHANGED => {
            if lparam.0 != 0 {
                let suggested = &*(lparam.0 as *const RECT);
                let dpi = window_dpi(hwnd).max(96.0);
                let width = (WINDOW_W * dpi / 96.0).round() as i32;
                let height = (WINDOW_H * dpi / 96.0).round() as i32;
                unsafe {
                    let _ = SetWindowPos(
                        hwnd,
                        HWND_TOPMOST,
                        suggested.left,
                        suggested.top,
                        width,
                        height,
                        Default::default(),
                    );
                }
            }
            crate::app::with_app(|app| {
                if let Some(settings) = app.settings.as_mut() {
                    settings.surface = None;
                    settings.render();
                }
            });
            LRESULT(0)
        }
        WM_SETTINGCHANGE => {
            if let Some(host) = crate::app::with_app(|app| app.host) {
                post_action(host, crate::app::WM_APP_REFRESH_THEME, 0);
            }
            LRESULT(0)
        }
        WM_ACTIVATE => LRESULT(0),
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}
