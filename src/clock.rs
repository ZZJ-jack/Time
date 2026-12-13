use std::mem::size_of;
use std::time::{Duration, Instant};

use windows::core::w;
use windows::Foundation::Numerics::Matrix3x2;
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::DirectWrite::{
    IDWriteTextFormat, DWRITE_FONT_WEIGHT_BLACK, DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
    DWRITE_TEXT_ALIGNMENT_CENTER,
};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, EndPaint, GetMonitorInfoW, InvalidateRect, MonitorFromPoint, MonitorFromWindow,
    MONITORINFO, MONITOR_DEFAULTTONEAREST, PAINTSTRUCT,
};
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, SetFocus, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, HHOOK, KBDLLHOOKSTRUCT, SetWindowsHookExW, UnhookWindowsHookEx,
    WH_KEYBOARD_LL, WM_SYSKEYDOWN,
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetCursorPos, KillTimer, LoadCursorW,
    PostMessageW, RegisterClassExW, SetCursor, SetForegroundWindow, SetTimer, SetWindowPos,
    ShowWindow, CS_HREDRAW, CS_VREDRAW, HWND_TOPMOST, IDC_ARROW, SWP_SHOWWINDOW, SW_HIDE, SW_SHOW,
    WM_CLOSE, WM_DISPLAYCHANGE, WM_DPICHANGED, WM_ERASEBKGND, WM_KEYDOWN, WM_MOUSEMOVE, WM_PAINT,
    WM_POWERBROADCAST, WM_SETCURSOR, WM_SETTINGCHANGE, WM_SIZE, WM_TIMER, WNDCLASSEXW,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

use crate::app::WM_APP_REFRESH_THEME;
use crate::gfx::{rgb, trim_memory, window_dpi, Canvas, Color, Rect};

pub const CLASS_NAME: windows::core::PCWSTR = w!("Time.Clock");
const TIMER_SECOND: usize = 11;
const TIMER_FRAME: usize = 12;
const DIGIT_X_SCALE: f32 = 0.85;
const DIGIT_Y_NUDGE: f32 = 0.052;

const ENTER_MS: f32 = 760.0;
const ENTER_STAGGER_MS: f32 = 70.0;
const ENTER_CARD_MS: f32 = 560.0;
const EXIT_MS: f32 = 260.0;
const THEME_MS: f32 = 420.0;
const TICK_MS: f32 = 320.0;
const FRAME_MS: u32 = 16;
const WM_MOUSELEAVE_MSG: u32 = 0x02A3;

struct ClockTheme {
    background: Color,
    card: Color,
    digit: Color,
}

fn theme(dark: bool) -> ClockTheme {
    if dark {
        ClockTheme {
            background: rgb(0x0B0C0E),
            card: rgb(0x1A1C20),
            digit: rgb(0xF4F5F7),
        }
    } else {
        ClockTheme {
            background: rgb(0xF2F3F5),
            card: rgb(0xFFFFFF),
            digit: rgb(0x303234),
        }
    }
}

fn lerp(from: Color, to: Color, t: f32) -> Color {
    let t = t.clamp(0.0, 1.0);
    Color {
        r: from.r + (to.r - from.r) * t,
        g: from.g + (to.g - from.g) * t,
        b: from.b + (to.b - from.b) * t,
        a: from.a + (to.a - from.a) * t,
    }
}

fn alpha(color: Color, value: f32) -> Color {
    Color {
        a: color.a * value.clamp(0.0, 1.0),
        ..color
    }
}

fn ease_out_quint(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(5)
}

fn ease_in_out_cubic(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    if t < 0.5 {
        4.0 * t * t * t
    } else {
        1.0 - (-2.0 * t + 2.0).powi(3) / 2.0
    }
}

fn smoothstep(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn ease_out_back_soft(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    let c1 = 0.72f32;
    let c3 = c1 + 1.0;
    1.0 + c3 * (t - 1.0).powi(3) + c1 * (t - 1.0).powi(2)
}

struct TickAnimation {
    started: Instant,
    old: [[u16; 2]; 3],
    changed: [bool; 3],
}

struct ThemeAnimation {
    started: Instant,
    from_dark: bool,
    to_dark: bool,
}

pub struct ClockWindow {
    pub hwnd: HWND,
    surface: Option<ClockSurface>,
    digits: [[u16; 2]; 3],
    dark: bool,
    visible: bool,
    entered_at: Option<Instant>,
    exiting_at: Option<Instant>,
    tick: Option<TickAnimation>,
    theme_anim: Option<ThemeAnimation>,
    hovered: Option<usize>,
    hover: [f32; 3],
    mouse_tracking: bool,
    last_frame: Instant,
    keyboard_hook: Option<HHOOK>,
}

struct ClockSurface {
    canvas: Canvas,
    digit_format: IDWriteTextFormat,
}

impl ClockWindow {
    pub fn create(instance: HINSTANCE) -> Result<Self, String> {
        unsafe {
            let cursor = LoadCursorW(None, IDC_ARROW).unwrap_or_default();
            let class = WNDCLASSEXW {
                cbSize: size_of::<WNDCLASSEXW>() as u32,
                style: CS_HREDRAW | CS_VREDRAW,
                lpfnWndProc: Some(clock_proc),
                hInstance: instance,
                hCursor: cursor,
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
            .map_err(|error| format!("Create clock window: {error}"))?;

            let mut clock = Self {
                hwnd,
                surface: None,
                digits: [[b'0' as u16; 2]; 3],
                dark: false,
                visible: false,
                entered_at: None,
                exiting_at: None,
                tick: None,
                theme_anim: None,
                hovered: None,
                hover: [0.0; 3],
                mouse_tracking: false,
                last_frame: Instant::now(),
                keyboard_hook: None,
            };
            clock.update_digits_raw();
            Ok(clock)
        }
    }

    pub fn show(&mut self, dark: bool) {
        crate::app::debug_log("clock.show");
        unsafe {
            if !self.visible {
                let monitor = monitor_under_cursor();
                let mut info = MONITORINFO {
                    cbSize: size_of::<MONITORINFO>() as u32,
                    ..Default::default()
                };
                if GetMonitorInfoW(monitor, &mut info).as_bool() {
                    let width = info.rcMonitor.right - info.rcMonitor.left;
                    let height = info.rcMonitor.bottom - info.rcMonitor.top;
                    let _ = SetWindowPos(
                        self.hwnd,
                        HWND_TOPMOST,
                        info.rcMonitor.left,
                        info.rcMonitor.top,
                        width,
                        height,
                        SWP_SHOWWINDOW,
                    );
                }
                let _ = ShowWindow(self.hwnd, SW_SHOW);
            }
            let _ = SetForegroundWindow(self.hwnd);
            let _ = SetFocus(self.hwnd);

            if self.visible {
                self.exiting_at = None;
                self.entered_at = None;
                self.tick = None;
                self.update_digits_raw();
                self.render_at();
                self.schedule_second();
                return;
            }

            self.dark = dark;
            self.visible = true;
            self.exiting_at = None;
            self.tick = None;
            self.theme_anim = None;
            self.entered_at = None;
            self.hovered = None;
            self.hover = [0.0; 3];
            self.mouse_tracking = false;
            self.last_frame = Instant::now();
            self.update_digits_raw();
            self.render_at();
            self.install_keyboard_hook();
            self.schedule_second();
        }
    }

    pub fn begin_hide(&mut self) {
        self.force_hide();
    }

    pub fn force_hide(&mut self) {
        if !self.visible {
            return;
        }
        self.remove_keyboard_hook();
        unsafe {
            let _ = KillTimer(self.hwnd, TIMER_SECOND);
            let _ = KillTimer(self.hwnd, TIMER_FRAME);
            let _ = ShowWindow(self.hwnd, SW_HIDE);
        }
        self.visible = false;
        self.entered_at = None;
        self.exiting_at = None;
        self.tick = None;
        self.hovered = None;
        self.hover = [0.0; 3];
        self.mouse_tracking = false;
        self.surface = None;
        trim_memory();
    }

    pub fn destroy(&mut self) {
        self.remove_keyboard_hook();
        if !self.hwnd.is_invalid() {
            unsafe {
                let _ = DestroyWindow(self.hwnd);
            }
            self.hwnd = HWND::default();
            self.surface = None;
        }
    }

    pub fn is_visible(&self) -> bool {
        self.visible
    }

    pub fn on_mouse_move(&mut self, px: i32, py: i32) {
        if !self.visible {
            return;
        }
        let Some(surface) = self.surface.as_ref() else {
            return;
        };
        let (width, height) = surface.canvas.size();
        let dpi = window_dpi(self.hwnd).max(96.0);
        let x = px as f32 * 96.0 / dpi;
        let y = py as f32 * 96.0 / dpi;
        let side = card_side(width, height);
        let gap = side * 0.165;
        let total = side * 3.0 + gap * 2.0;
        let left = (width - total) * 0.5;
        let top = (height - side) * 0.5;

        let hovered = if y >= top && y <= top + side {
            let mut found = None;
            for index in 0..3 {
                let card_x = left + index as f32 * (side + gap);
                if x >= card_x && x <= card_x + side {
                    found = Some(index);
                    break;
                }
            }
            found
        } else {
            None
        };

        if !self.mouse_tracking {
            let mut track = TRACKMOUSEEVENT {
                cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: self.hwnd,
                dwHoverTime: 0,
            };
            unsafe {
                let _ = TrackMouseEvent(&mut track);
            }
            self.mouse_tracking = true;
        }

        if hovered != self.hovered {
            self.hovered = hovered;
            self.schedule_frame();
        }
    }

    pub fn on_mouse_leave(&mut self) {
        self.mouse_tracking = false;
        if self.hovered.take().is_some() {
            self.schedule_frame();
        }
    }

    fn install_keyboard_hook(&mut self) {
        if self.keyboard_hook.is_some() {
            return;
        }
        unsafe {
            let module = GetModuleHandleW(None).unwrap_or_default();
            if let Ok(hook) = SetWindowsHookExW(
                WH_KEYBOARD_LL,
                Some(keyboard_hook_proc),
                HINSTANCE(module.0),
                0,
            ) {
                self.keyboard_hook = Some(hook);
            }
        }
    }

    fn remove_keyboard_hook(&mut self) {
        if let Some(hook) = self.keyboard_hook.take() {
            unsafe {
                let _ = UnhookWindowsHookEx(hook);
            }
        }
    }

    fn update_hover(&mut self, now: Instant) {
        let dt = now
            .saturating_duration_since(self.last_frame)
            .as_secs_f32()
            .clamp(0.0, 0.05);
        self.last_frame = now;
        let response = 1.0 - (-dt * 17.0).exp();
        for index in 0..3 {
            let target = if self.hovered == Some(index) { 1.0 } else { 0.0 };
            let delta = target - self.hover[index];
            if delta.abs() > 0.0005 {
                self.hover[index] += delta * response;
                if (target - self.hover[index]).abs() < 0.001 {
                    self.hover[index] = target;
                }
            } else {
                self.hover[index] = target;
            }
        }
    }

    fn hover_is_animating(&self) -> bool {
        for index in 0..3 {
            let target = if self.hovered == Some(index) { 1.0 } else { 0.0 };
            if (target - self.hover[index]).abs() > 0.002 {
                return true;
            }
        }
        false
    }

    pub fn set_dark(&mut self, dark: bool) {
        if self.dark == dark {
            return;
        }
        self.dark = dark;
        self.theme_anim = None;
        if self.visible {
            self.render_at();
        }
    }

    fn update_digits_raw(&mut self) {
        unsafe {
            let now = GetLocalTime();
            fill_two(&mut self.digits[0], now.wHour);
            fill_two(&mut self.digits[1], now.wMinute);
            fill_two(&mut self.digits[2], now.wSecond);
        }
    }

    fn update_and_animate_digits(&mut self, _now: Instant) {
        self.update_digits_raw();
    }

    fn schedule_second(&self) {
        unsafe {
            let now = GetLocalTime();
            let delay = (1020u32.saturating_sub(now.wMilliseconds as u32)).clamp(30, 1050);
            let _ = SetTimer(self.hwnd, TIMER_SECOND, delay, None);
        }
    }

    fn schedule_frame(&self) {
        unsafe {
            let _ = SetTimer(self.hwnd, TIMER_FRAME, FRAME_MS, None);
        }
    }

    fn animations_active(&self) -> bool {
        if self.exiting_at.is_some() {
            return true;
        }
        if let Some(start) = self.entered_at {
            let elapsed = start.elapsed().as_secs_f32() * 1000.0;
            if elapsed < ENTER_MS {
                return true;
            }
        }
        if let Some(animation) = self.theme_anim.as_ref() {
            if animation.started.elapsed() < Duration::from_millis(THEME_MS as u64) {
                return true;
            }
        }
        if let Some(tick) = self.tick.as_ref() {
            if tick.started.elapsed() < Duration::from_millis(TICK_MS as u64) {
                return true;
            }
        }
        if self.hover_is_animating() {
            return true;
        }
        false
    }

    fn on_frame(&mut self) {
        if let Some(start) = self.exiting_at {
            if start.elapsed() >= Duration::from_millis(EXIT_MS as u64) {
                self.finish_exit();
                return;
            }
        }
        self.render_at();

        if self.animations_active() {
            self.schedule_frame();
        } else {
            unsafe {
                let _ = KillTimer(self.hwnd, TIMER_FRAME);
            }
            self.entered_at = None;
            self.tick = None;
            self.theme_anim = None;
            trim_memory();
        }
    }

    fn finish_exit(&mut self) {
        self.remove_keyboard_hook();
        crate::app::debug_log("clock.finish_exit");
        unsafe {
            let _ = KillTimer(self.hwnd, TIMER_SECOND);
            let _ = KillTimer(self.hwnd, TIMER_FRAME);
            let _ = ShowWindow(self.hwnd, SW_HIDE);
        }
        self.visible = false;
        self.entered_at = None;
        self.exiting_at = None;
        self.tick = None;
        self.theme_anim = None;
        self.hovered = None;
        self.hover = [0.0; 3];
        self.mouse_tracking = false;
        self.surface = None;
        trim_memory();
    }

    fn paint(&mut self) {
        let mut paint = PAINTSTRUCT::default();
        unsafe {
            let _ = BeginPaint(self.hwnd, &mut paint);
        }
        self.render_at();
        unsafe {
            let _ = EndPaint(self.hwnd, &paint);
        }
    }

    fn render_at(&mut self) {
        if !self.visible {
            return;
        }
        self.update_hover(Instant::now());
        if self.surface.is_none() {
            let canvas = match Canvas::new(self.hwnd) {
                Ok(canvas) => canvas,
                Err(_) => return,
            };
            let (width, height) = canvas.size();
            let side = card_side(width, height);
            let format = match canvas.text_format(
                "Arial Black",
                side * 0.815,
                DWRITE_FONT_WEIGHT_BLACK,
                DWRITE_TEXT_ALIGNMENT_CENTER,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            ) {
                Ok(format) => format,
                Err(_) => return,
            };
            self.surface = Some(ClockSurface {
                canvas,
                digit_format: format,
            });
        }

        let Some(surface) = self.surface.as_ref() else {
            return;
        };
        let (width, height) = surface.canvas.size();
        let side = card_side(width, height);
        let gap = side * 0.165;
        let total = side * 3.0 + gap * 2.0;
        let left = (width - total) * 0.5;
        let top = (height - side) * 0.5;
        let radius = side * 0.145;

        let (theme_from, theme_to, theme_t) = if let Some(animation) = self.theme_anim.as_ref() {
            let progress = (animation.started.elapsed().as_secs_f32() * 1000.0 / THEME_MS)
                .clamp(0.0, 1.0);
            if progress >= 1.0 {
                (theme(self.dark), theme(self.dark), 1.0)
            } else {
                (theme(animation.from_dark), theme(animation.to_dark), smoothstep(progress))
            }
        } else {
            (theme(self.dark), theme(self.dark), 1.0)
        };
        let background = lerp(theme_from.background, theme_to.background, theme_t);
        let card_color = lerp(theme_from.card, theme_to.card, theme_t);
        let digit_color = lerp(theme_from.digit, theme_to.digit, theme_t);

        let enter_elapsed = self
            .entered_at
            .map(|start| start.elapsed().as_secs_f32() * 1000.0)
            .unwrap_or(ENTER_MS);
        let exit_progress = self
            .exiting_at
            .map(|start| {
                ease_in_out_cubic((start.elapsed().as_secs_f32() * 1000.0 / EXIT_MS).clamp(0.0, 1.0))
            })
            .unwrap_or(0.0);
        let tick_progress = self.tick.as_ref().map(|tick| {
            (tick.started.elapsed().as_secs_f32() * 1000.0 / TICK_MS).clamp(0.0, 1.0)
        });

        surface.canvas.begin();
        surface.canvas.clear(background);

        for index in 0..3 {
            let delay = index as f32 * ENTER_STAGGER_MS;
            let enter = if enter_elapsed <= delay {
                0.0
            } else {
                ((enter_elapsed - delay) / ENTER_CARD_MS).clamp(0.0, 1.0)
            };
            let enter_scale = 0.955 + 0.045 * ease_out_back_soft(enter);
            let enter_y = (1.0 - ease_out_quint(enter)) * 26.0;
            let enter_alpha = smoothstep(enter);
            let exit_alpha = 1.0 - smoothstep(exit_progress);
            let exit_scale = 1.0 - 0.045 * exit_progress;
            let exit_y = ease_in_out_cubic(exit_progress) * 30.0;
            let hover_amount = self.hover[index];
            let hover_scale = 1.0 + 0.016 * hover_amount;
            let hover_y = -6.0 * hover_amount;

            let base_x = left + index as f32 * (side + gap);
            let center_x = base_x + side * 0.5;
            let center_y = top + side * 0.5 + enter_y + exit_y + hover_y;
            let scale = enter_scale * exit_scale * hover_scale;
            let visual_side = side * scale;
            let card = Rect::new(
                center_x - visual_side * 0.5,
                center_y - visual_side * 0.5,
                visual_side,
                visual_side,
            );
            let vis = enter_alpha * exit_alpha;

            if hover_amount > 0.005 && vis > 0.005 {
                for (spread, strength) in [(18.0, 0.012), (10.0, 0.018), (4.0, 0.026)] {
                    surface.canvas.fill_round_rect(
                        Rect::new(
                            card.x - spread * hover_amount,
                            card.y - spread * hover_amount + 9.0 * hover_amount,
                            card.w + spread * 2.0 * hover_amount,
                            card.h + spread * 2.0 * hover_amount,
                        ),
                        radius * scale + spread * hover_amount,
                        Color {
                            r: 0.0,
                            g: 0.0,
                            b: 0.0,
                            a: strength * hover_amount * vis,
                        },
                    );
                }
            }

            surface
                .canvas
                .fill_round_rect(card, radius * scale, alpha(card_color, vis));

            if vis > 0.001 {
                let text_rect = Rect::new(
                    center_x - side * 0.5,
                    center_y - side * 0.5 - side * DIGIT_Y_NUDGE,
                    side,
                    side,
                );
                let sx = DIGIT_X_SCALE * scale;
                let base_transform = Matrix3x2 {
                    M11: sx,
                    M12: 0.0,
                    M21: 0.0,
                    M22: scale,
                    M31: center_x * (1.0 - sx),
                    M32: center_y * (1.0 - scale),
                };
                let ticking = tick_progress
                    .filter(|progress| *progress < 1.0)
                    .zip(self.tick.as_ref())
                    .filter(|(_, tick)| tick.changed[index]);

                surface.canvas.push_clip(card);
                if let Some((progress, tick)) = ticking {
                    let slide = side * 0.15;
                    let out = ease_out_quint(progress);
                    let new = ease_out_quint(progress);
                    let blur = side * 0.013 * (1.0 - (2.0 * progress - 1.0).abs());
                    let old_alpha = 1.0 - smoothstep((progress * 1.17).clamp(0.0, 1.0));
                    let new_alpha = smoothstep(((progress - 0.06) / 0.94).clamp(0.0, 1.0));

                    draw_blurred_digit(
                        &surface.canvas,
                        &surface.digit_format,
                        &tick.old[index],
                        text_rect,
                        alpha(digit_color, vis * old_alpha),
                        Matrix3x2 {
                            M32: base_transform.M32 - slide * out,
                            ..base_transform
                        },
                        blur,
                    );
                    draw_blurred_digit(
                        &surface.canvas,
                        &surface.digit_format,
                        &self.digits[index],
                        text_rect,
                        alpha(digit_color, vis * new_alpha),
                        Matrix3x2 {
                            M32: base_transform.M32 + slide * (1.0 - new),
                            ..base_transform
                        },
                        blur,
                    );
                } else {
                    surface.canvas.set_transform(base_transform);
                    surface.canvas.draw_text_wide(
                        &self.digits[index],
                        &surface.digit_format,
                        text_rect,
                        alpha(digit_color, vis),
                    );
                }
                surface.canvas.pop_clip();
                surface.canvas.reset_transform();
            }
        }

        let _ = surface.canvas.end();
        if !self.animations_active() {
            // Return the Direct2D/DWM shared pages once the clock is still again.
            trim_memory();
        }
    }

    fn show_second_timer(&mut self) {
        if !self.visible {
            return;
        }
        let now = Instant::now();
        self.update_and_animate_digits(now);
        self.render_at();
        self.schedule_second();
    }
}

fn card_side(width: f32, height: f32) -> f32 {
    // Reproduces the reference composition: square cards, 39% of viewport height,
    // with just enough breathing room for portrait and ultrawide displays.
    (height * 0.39).min(width * 0.244).max(48.0)
}

fn fill_two(target: &mut [u16; 2], value: u16) {
    target[0] = b'0' as u16 + (value / 10) % 10;
    target[1] = b'0' as u16 + value % 10;
}

/// A lightweight vertical motion blur: three offset draws, no offscreen effect graph.
/// Used only for the ~320 ms slide between two seconds.
fn draw_blurred_digit(
    canvas: &Canvas,
    format: &IDWriteTextFormat,
    digits: &[u16],
    rect: Rect,
    color: Color,
    base: Matrix3x2,
    blur: f32,
) {
    if blur > 0.35 && color.a > 0.01 {
        for (offset, weight) in [(-blur, 0.22), (0.0, 0.56), (blur, 0.22)] {
            canvas.set_transform(Matrix3x2 {
                M32: base.M32 + offset,
                ..base
            });
            canvas.draw_text_wide(digits, format, rect, alpha(color, weight));
        }
    } else {
        canvas.set_transform(base);
        canvas.draw_text_wide(digits, format, rect, color);
    }
}

fn monitor_under_cursor() -> windows::Win32::Graphics::Gdi::HMONITOR {
    unsafe {
        let mut point = POINT::default();
        if GetCursorPos(&mut point).is_ok() {
            return MonitorFromPoint(point, MONITOR_DEFAULTTONEAREST);
        }
        MonitorFromWindow(HWND::default(), MONITOR_DEFAULTTONEAREST)
    }
}

fn refresh_fullscreen_geometry(hwnd: HWND) {
    unsafe {
        let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if GetMonitorInfoW(monitor, &mut info).as_bool() {
            let _ = SetWindowPos(
                hwnd,
                HWND_TOPMOST,
                info.rcMonitor.left,
                info.rcMonitor.top,
                info.rcMonitor.right - info.rcMonitor.left,
                info.rcMonitor.bottom - info.rcMonitor.top,
                SWP_SHOWWINDOW,
            );
        }
    }
}

unsafe extern "system" fn clock_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_PAINT => {
            crate::app::with_app(|app| app.clock.paint());
            LRESULT(0)
        }
        WM_TIMER if wparam.0 == TIMER_SECOND => {
            crate::app::with_app(|app| app.clock.show_second_timer());
            LRESULT(0)
        }
        WM_TIMER if wparam.0 == TIMER_FRAME => {
            crate::app::with_app(|app| app.clock.on_frame());
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            let x = (lparam.0 & 0xFFFF) as i16 as i32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            crate::app::with_app(|app| app.clock.on_mouse_move(x, y));
            LRESULT(0)
        }
        WM_MOUSELEAVE_MSG => {
            crate::app::with_app(|app| app.clock.on_mouse_leave());
            LRESULT(0)
        }
        WM_KEYDOWN => {
            crate::app::debug_log(&format!("clock WM_KEYDOWN {:#x}", wparam.0));
            if wparam.0 == 0x1B && std::env::var_os("TIME_IGNORE_ESC").is_none() {
                crate::app::request_hide_clock();
            }
            LRESULT(0)
        }
        WM_CLOSE => {
            crate::app::debug_log("clock WM_CLOSE");
            crate::app::request_hide_clock();
            LRESULT(0)
        }
        WM_ERASEBKGND => LRESULT(1),
        WM_SIZE => {
            crate::app::with_app(|app| {
                app.clock.surface = None;
                if app.clock.visible {
                    let _ = InvalidateRect(hwnd, None, false);
                }
            });
            LRESULT(0)
        }
        WM_DPICHANGED => {
            if lparam.0 != 0 {
                let suggested = &*(lparam.0 as *const RECT);
                unsafe {
                    let _ = SetWindowPos(
                        hwnd,
                        HWND_TOPMOST,
                        suggested.left,
                        suggested.top,
                        suggested.right - suggested.left,
                        suggested.bottom - suggested.top,
                        SWP_SHOWWINDOW,
                    );
                }
            }
            crate::app::with_app(|app| {
                app.clock.surface = None;
                let _ = InvalidateRect(hwnd, None, false);
            });
            LRESULT(0)
        }
        WM_DISPLAYCHANGE => {
            refresh_fullscreen_geometry(hwnd);
            crate::app::with_app(|app| {
                app.clock.surface = None;
                let _ = InvalidateRect(hwnd, None, false);
            });
            LRESULT(0)
        }
        WM_SETTINGCHANGE => {
            if let Some(host) = crate::app::with_app(|app| app.host) {
                unsafe {
                    let _ = PostMessageW(host, WM_APP_REFRESH_THEME, WPARAM(0), LPARAM(0));
                }
            }
            LRESULT(0)
        }
        WM_POWERBROADCAST => {
            crate::app::with_app(|app| {
                app.clock.surface = None;
                let _ = InvalidateRect(hwnd, None, false);
            });
            LRESULT(0)
        }
        WM_SETCURSOR => {
            unsafe {
                let _ = SetCursor(LoadCursorW(None, IDC_ARROW).unwrap_or_default());
            }
            LRESULT(1)
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

fn escape_modifiers_down() -> bool {
    unsafe {
        [0x11u16, 0x12, 0x10, 0x5B, 0x5C]
            .into_iter()
            .any(|key| (GetAsyncKeyState(key as i32) as u16 & 0x8000) != 0)
    }
}

unsafe extern "system" fn keyboard_hook_proc(
    code: i32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if code >= 0 && (wparam.0 as u32 == WM_KEYDOWN || wparam.0 as u32 == WM_SYSKEYDOWN) {
        let key = &*(lparam.0 as *const KBDLLHOOKSTRUCT);
        if key.vkCode == 0x1B && !escape_modifiers_down() && crate::app::global_escape_allowed() {
            crate::app::request_hide_clock();
            return LRESULT(1);
        }
    }
    CallNextHookEx(None, code, wparam, lparam)
}

