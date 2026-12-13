use std::cell::RefCell;

use windows::core::HSTRING;
use windows::Foundation::Numerics::Matrix3x2;
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_UNKNOWN, D2D1_COLOR_F, D2D1_PIXEL_FORMAT, D2D_POINT_2F, D2D_RECT_F,
    D2D_SIZE_F, D2D_SIZE_U,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateFactory, ID2D1Factory, ID2D1HwndRenderTarget, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
    D2D1_DRAW_TEXT_OPTIONS_CLIP, D2D1_ELLIPSE, D2D1_FACTORY_OPTIONS,
    D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_FEATURE_LEVEL_DEFAULT,
    D2D1_HWND_RENDER_TARGET_PROPERTIES, D2D1_PRESENT_OPTIONS_NONE, D2D1_RENDER_TARGET_PROPERTIES,
    D2D1_RENDER_TARGET_TYPE_DEFAULT, D2D1_RENDER_TARGET_USAGE_NONE, D2D1_ROUNDED_RECT,
};
use windows::Win32::Graphics::DirectWrite::{
    DWriteCreateFactory, IDWriteFactory, IDWriteTextFormat, DWRITE_FACTORY_TYPE_SHARED,
    DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT,
    DWRITE_MEASURING_MODE_NATURAL, DWRITE_PARAGRAPH_ALIGNMENT, DWRITE_TEXT_ALIGNMENT,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_UNKNOWN;
use windows::Win32::System::ProcessStatus::EmptyWorkingSet;
use windows::Win32::System::Threading::{GetCurrentProcess, SetProcessWorkingSetSize};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::WindowsAndMessaging::GetClientRect;

pub type Color = D2D1_COLOR_F;

pub fn rgb(hex: u32) -> Color {
    rgba(hex, 1.0)
}

pub fn rgba(hex: u32, alpha: f32) -> Color {
    Color {
        r: ((hex >> 16) & 0xFF) as f32 / 255.0,
        g: ((hex >> 8) & 0xFF) as f32 / 255.0,
        b: (hex & 0xFF) as f32 / 255.0,
        a: alpha,
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    pub fn contains(self, x: f32, y: f32) -> bool {
        x >= self.x && x <= self.x + self.w && y >= self.y && y <= self.y + self.h
    }
}

/// A lazily-created, window-owned Direct2D surface.
///
/// There is deliberately no swap chain, animation loop or retained brush cache.
/// The GPU surface exists only while its window is on screen and is dropped on hide.
pub struct Canvas {
    _factory: ID2D1Factory,
    dwrite: IDWriteFactory,
    target: ID2D1HwndRenderTarget,
    brush: RefCell<Option<windows::Win32::Graphics::Direct2D::ID2D1SolidColorBrush>>,
}

impl Canvas {
    pub fn new(hwnd: HWND) -> Result<Self, String> {
        unsafe {
            let options = D2D1_FACTORY_OPTIONS::default();
            let factory: ID2D1Factory = D2D1CreateFactory(
                D2D1_FACTORY_TYPE_SINGLE_THREADED,
                Some(&options),
            )
            .map_err(|error| format!("Direct2D factory: {error}"))?;
            let dwrite: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)
                .map_err(|error| format!("DirectWrite factory: {error}"))?;

            let mut client = RECT::default();
            GetClientRect(hwnd, &mut client)
                .map_err(|error| format!("GetClientRect: {error}"))?;
            let width = (client.right - client.left).max(1) as u32;
            let height = (client.bottom - client.top).max(1) as u32;
            let dpi = window_dpi(hwnd);

            let properties = D2D1_RENDER_TARGET_PROPERTIES {
                r#type: D2D1_RENDER_TARGET_TYPE_DEFAULT,
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_UNKNOWN,
                    alphaMode: D2D1_ALPHA_MODE_UNKNOWN,
                },
                dpiX: dpi,
                dpiY: dpi,
                usage: D2D1_RENDER_TARGET_USAGE_NONE,
                minLevel: D2D1_FEATURE_LEVEL_DEFAULT,
            };
            let hwnd_properties = D2D1_HWND_RENDER_TARGET_PROPERTIES {
                hwnd,
                pixelSize: D2D_SIZE_U { width, height },
                presentOptions: D2D1_PRESENT_OPTIONS_NONE,
            };
            let target = factory
                .CreateHwndRenderTarget(&properties, &hwnd_properties)
                .map_err(|error| format!("CreateHwndRenderTarget: {error}"))?;
            target.SetDpi(dpi, dpi);
            target.SetTextAntialiasMode(
                windows::Win32::Graphics::Direct2D::D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE,
            );

            Ok(Self {
                _factory: factory,
                dwrite,
                target,
                brush: RefCell::new(None),
            })
        }
    }

    /// One reusable brush per window. Direct2D serializes the current colour into
    /// each draw command, so mutating it between primitives avoids hundreds of
    /// short-lived GPU brush allocations during animation frames.
    fn brush(&self, color: Color) -> Option<windows::Win32::Graphics::Direct2D::ID2D1SolidColorBrush> {
        let mut slot = self.brush.borrow_mut();
        if let Some(brush) = slot.as_ref() {
            unsafe { brush.SetColor(&color) };
            return Some(brush.clone());
        }
        match unsafe { self.target.CreateSolidColorBrush(&color, None) } {
            Ok(brush) => {
                *slot = Some(brush.clone());
                Some(brush)
            }
            Err(_) => None,
        }
    }

    pub fn size(&self) -> (f32, f32) {
        let size: D2D_SIZE_F = unsafe { self.target.GetSize() };
        (size.width.max(1.0), size.height.max(1.0))
    }

    pub fn begin(&self) {
        unsafe { self.target.BeginDraw() };
    }

    pub fn end(&self) -> Result<(), String> {
        unsafe {
            self.target
                .EndDraw(None, None)
                .map_err(|error| error.to_string())
        }
    }

    pub fn clear(&self, color: Color) {
        unsafe { self.target.Clear(Some(&color)) };
    }

    pub fn fill_rect(&self, rect: Rect, color: Color) {
        unsafe {
            if let Some(brush) = self.brush(color) {
                self.target.FillRectangle(
                    &D2D_RECT_F {
                        left: rect.x,
                        top: rect.y,
                        right: rect.x + rect.w,
                        bottom: rect.y + rect.h,
                    },
                    &brush,
                );
            }
        }
    }

    pub fn fill_round_rect(&self, rect: Rect, radius: f32, color: Color) {
        unsafe {
            if let Some(brush) = self.brush(color) {
                self.target.FillRoundedRectangle(
                    &D2D1_ROUNDED_RECT {
                        rect: D2D_RECT_F {
                            left: rect.x,
                            top: rect.y,
                            right: rect.x + rect.w,
                            bottom: rect.y + rect.h,
                        },
                        radiusX: radius,
                        radiusY: radius,
                    },
                    &brush,
                );
            }
        }
    }

    pub fn stroke_round_rect(&self, rect: Rect, radius: f32, width: f32, color: Color) {
        unsafe {
            if let Some(brush) = self.brush(color) {
                self.target.DrawRoundedRectangle(
                    &D2D1_ROUNDED_RECT {
                        rect: D2D_RECT_F {
                            left: rect.x,
                            top: rect.y,
                            right: rect.x + rect.w,
                            bottom: rect.y + rect.h,
                        },
                        radiusX: radius,
                        radiusY: radius,
                    },
                    &brush,
                    width,
                    None,
                );
            }
        }
    }

    pub fn fill_circle(&self, cx: f32, cy: f32, radius: f32, color: Color) {
        unsafe {
            if let Some(brush) = self.brush(color) {
                self.target.FillEllipse(
                    &D2D1_ELLIPSE {
                        point: D2D_POINT_2F { x: cx, y: cy },
                        radiusX: radius,
                        radiusY: radius,
                    },
                    &brush,
                );
            }
        }
    }

    pub fn stroke_circle(&self, cx: f32, cy: f32, radius: f32, width: f32, color: Color) {
        unsafe {
            if let Some(brush) = self.brush(color) {
                self.target.DrawEllipse(
                    &D2D1_ELLIPSE {
                        point: D2D_POINT_2F { x: cx, y: cy },
                        radiusX: radius,
                        radiusY: radius,
                    },
                    &brush,
                    width,
                    None,
                );
            }
        }
    }

    pub fn line(&self, x1: f32, y1: f32, x2: f32, y2: f32, width: f32, color: Color) {
        unsafe {
            if let Some(brush) = self.brush(color) {
                self.target.DrawLine(
                    D2D_POINT_2F { x: x1, y: y1 },
                    D2D_POINT_2F { x: x2, y: y2 },
                    &brush,
                    width,
                    None,
                );
            }
        }
    }

    pub fn push_clip(&self, rect: Rect) {
        unsafe {
            self.target.PushAxisAlignedClip(
                &D2D_RECT_F {
                    left: rect.x,
                    top: rect.y,
                    right: rect.x + rect.w,
                    bottom: rect.y + rect.h,
                },
                D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
            );
        }
    }

    pub fn pop_clip(&self) {
        unsafe { self.target.PopAxisAlignedClip() };
    }

    pub fn set_transform(&self, transform: Matrix3x2) {
        unsafe { self.target.SetTransform(&transform) };
    }

    pub fn reset_transform(&self) {
        unsafe {
            self.target.SetTransform(&Matrix3x2 {
                M11: 1.0,
                M12: 0.0,
                M21: 0.0,
                M22: 1.0,
                M31: 0.0,
                M32: 0.0,
            })
        };
    }

    pub fn text_format(
        &self,
        family: &str,
        size: f32,
        weight: DWRITE_FONT_WEIGHT,
        alignment: DWRITE_TEXT_ALIGNMENT,
        paragraph: DWRITE_PARAGRAPH_ALIGNMENT,
    ) -> Result<IDWriteTextFormat, String> {
        unsafe {
            let family = HSTRING::from(family);
            let format = self
                .dwrite
                .CreateTextFormat(
                    &family,
                    None,
                    weight,
                    DWRITE_FONT_STYLE_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL,
                    size,
                    &HSTRING::from("zh-CN"),
                )
                .map_err(|error| format!("CreateTextFormat: {error}"))?;
            format
                .SetTextAlignment(alignment)
                .map_err(|error| error.to_string())?;
            format
                .SetParagraphAlignment(paragraph)
                .map_err(|error| error.to_string())?;
            Ok(format)
        }
    }

    pub fn draw_text(&self, text: &str, format: &IDWriteTextFormat, rect: Rect, color: Color) {
        let wide: Vec<u16> = text.encode_utf16().collect();
        self.draw_text_wide(&wide, format, rect, color);
    }

    pub fn draw_text_wide(
        &self,
        wide: &[u16],
        format: &IDWriteTextFormat,
        rect: Rect,
        color: Color,
    ) {
        if wide.is_empty() {
            return;
        }
        unsafe {
            if let Some(brush) = self.brush(color) {
                self.target.DrawText(
                    wide,
                    format,
                    &D2D_RECT_F {
                        left: rect.x,
                        top: rect.y,
                        right: rect.x + rect.w,
                        bottom: rect.y + rect.h,
                    },
                    &brush,
                    D2D1_DRAW_TEXT_OPTIONS_CLIP,
                    DWRITE_MEASURING_MODE_NATURAL,
                );
            }
        }
    }
}

pub fn window_dpi(hwnd: HWND) -> f32 {
    let dpi = unsafe { GetDpiForWindow(hwnd) };
    if dpi == 0 {
        96.0
    } else {
        dpi as f32
    }
}

/// Return reclaimable pages after a window's GPU surface has been dropped.
/// Called only when no Time window is visible, never during an active paint.
pub fn trim_memory() {
    unsafe {
        let process = GetCurrentProcess();
        let _ = EmptyWorkingSet(process);
        let _ = SetProcessWorkingSetSize(process, usize::MAX, usize::MAX);
    }
}
