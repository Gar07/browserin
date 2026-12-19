//! Direct2D + DirectWrite + WIC rendering helpers for crisp per-monitor DPI UI painting.

use std::mem::ManuallyDrop;

use windows::core::w;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_FIGURE_BEGIN_FILLED, D2D1_FIGURE_END_CLOSED,
    D2D1_PIXEL_FORMAT, D2D_RECT_F, D2D_SIZE_F, D2D_SIZE_U,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateFactory, ID2D1Bitmap, ID2D1Factory, ID2D1HwndRenderTarget, ID2D1StrokeStyle,
    D2D1_BITMAP_PROPERTIES, D2D1_CAP_STYLE_ROUND, D2D1_DRAW_TEXT_OPTIONS_CLIP,
    D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_HWND_RENDER_TARGET_PROPERTIES, D2D1_LINE_JOIN_ROUND,
    D2D1_PRESENT_OPTIONS_NONE, D2D1_RENDER_TARGET_PROPERTIES, D2D1_ROUNDED_RECT,
    D2D1_STROKE_STYLE_PROPERTIES, D2D1_ARC_SEGMENT, D2D1_ARC_SIZE_SMALL,
    D2D1_SWEEP_DIRECTION_CLOCKWISE, ID2D1PathGeometry,
};
use windows::Win32::Graphics::DirectWrite::{
    DWriteCreateFactory, IDWriteFactory, IDWriteTextFormat, DWRITE_FACTORY_TYPE_SHARED,
    DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT_NORMAL,
    DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_MEASURING_MODE_NATURAL,
    DWRITE_PARAGRAPH_ALIGNMENT_CENTER, DWRITE_PARAGRAPH_ALIGNMENT_NEAR,
    DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_TEXT_ALIGNMENT_TRAILING,
    DWRITE_TRIMMING, DWRITE_TRIMMING_GRANULARITY_CHARACTER, DWRITE_WORD_WRAPPING_NO_WRAP,
    DWRITE_WORD_WRAPPING_WRAP,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_WICPixelFormat32bppPBGRA, IWICImagingFactory,
    WICBitmapDitherTypeNone, WICBitmapPaletteTypeCustom, WICDecodeMetadataCacheOnDemand,
};
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER};
use windows::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass, SHCreateMemStream};
use windows::Win32::UI::WindowsAndMessaging::WM_CHAR;

#[derive(Clone, Copy)]
pub(crate) enum TextAlign {
    Left,
    Center,
    Right,
}

pub(crate) struct D2dFactorySet {
    pub d2d: ID2D1Factory,
    pub dwrite: IDWriteFactory,
    pub wic: IWICImagingFactory,
    pub round_stroke: ID2D1StrokeStyle,
    pub ui_12: IDWriteTextFormat,
    pub ui_12_bold: IDWriteTextFormat,
    pub ui_tab: IDWriteTextFormat,
    pub ui_tab_bold: IDWriteTextFormat,
    pub ui_11: IDWriteTextFormat,
    pub ui_10_bold: IDWriteTextFormat,
    pub ui_14_bold: IDWriteTextFormat,
    pub ui_20_bold: IDWriteTextFormat,
    pub ui_12_wrap: IDWriteTextFormat,
    pub ui_12_wrap_top: IDWriteTextFormat,
}

impl D2dFactorySet {
    pub fn new() -> windows::core::Result<Self> {
        let d2d: ID2D1Factory =
            unsafe { D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)? };
        let dwrite: IDWriteFactory = unsafe { DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)? };
        let wic: IWICImagingFactory =
            unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)? };
        let round_stroke = unsafe {
            let props = D2D1_STROKE_STYLE_PROPERTIES {
                startCap: D2D1_CAP_STYLE_ROUND,
                endCap: D2D1_CAP_STYLE_ROUND,
                dashCap: D2D1_CAP_STYLE_ROUND,
                lineJoin: D2D1_LINE_JOIN_ROUND,
                miterLimit: 10.0,
                ..Default::default()
            };
            d2d.CreateStrokeStyle(&props, None)?
        };

        let make_ui = |size: f32, bold: bool, wrap: bool| -> windows::core::Result<IDWriteTextFormat> {
            let weight = if bold {
                DWRITE_FONT_WEIGHT_SEMI_BOLD
            } else {
                DWRITE_FONT_WEIGHT_NORMAL
            };
            unsafe {
                let fmt = dwrite.CreateTextFormat(
                    w!("Segoe UI"),
                    None,
                    weight,
                    DWRITE_FONT_STYLE_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL,
                    size,
                    w!("id-ID"),
                )?;
                fmt.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
                if !wrap {
                    fmt.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
                    let trim = DWRITE_TRIMMING {
                        granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                        delimiter: 0,
                        delimiterCount: 0,
                    };
                    let ellipsis = dwrite.CreateEllipsisTrimmingSign(&fmt)?;
                    fmt.SetTrimming(&trim, &ellipsis)?;
                } else {
                    fmt.SetWordWrapping(DWRITE_WORD_WRAPPING_WRAP)?;
                }
                Ok(fmt)
            }
        };

        let ui_12_wrap_top = make_ui(12.5, false, true)?;
        unsafe {
            ui_12_wrap_top.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_NEAR)?;
        }

        Ok(Self {
            ui_12: make_ui(12.5, false, false)?,
            ui_12_bold: make_ui(12.5, true, false)?,
            ui_tab: make_ui(11.5, false, false)?,
            ui_tab_bold: make_ui(11.5, true, false)?,
            ui_11: make_ui(11.0, false, false)?,
            ui_10_bold: make_ui(10.0, true, false)?,
            ui_14_bold: make_ui(14.5, true, false)?,
            ui_20_bold: make_ui(20.0, true, false)?,
            ui_12_wrap: make_ui(12.0, false, true)?,
            ui_12_wrap_top,
            d2d,
            dwrite,
            wic,
            round_stroke,
        })
    }

    pub fn create_hwnd_target(
        &self,
        hwnd: HWND,
        width_px: u32,
        height_px: u32,
    ) -> windows::core::Result<ID2D1HwndRenderTarget> {
        let rt_props = D2D1_RENDER_TARGET_PROPERTIES {
            dpiX: 96.0,
            dpiY: 96.0,
            ..Default::default()
        };
        let hwnd_props = D2D1_HWND_RENDER_TARGET_PROPERTIES {
            hwnd,
            pixelSize: D2D_SIZE_U {
                width: width_px.max(1),
                height: height_px.max(1),
            },
            presentOptions: D2D1_PRESENT_OPTIONS_NONE,
        };
        unsafe { self.d2d.CreateHwndRenderTarget(&rt_props, &hwnd_props) }
    }
}

pub(crate) fn decode_png_bitmap(
    factories: &D2dFactorySet,
    rt: &ID2D1HwndRenderTarget,
    bytes: &[u8],
) -> Option<ID2D1Bitmap> {
    if bytes.is_empty() {
        return None;
    }
    unsafe {
        let stream = SHCreateMemStream(Some(bytes))?;
        let decoder = factories
            .wic
            .CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnDemand)
            .ok()?;
        let frame = decoder.GetFrame(0).ok()?;
        let converter = factories.wic.CreateFormatConverter().ok()?;
        converter
            .Initialize(
                &frame,
                &GUID_WICPixelFormat32bppPBGRA,
                WICBitmapDitherTypeNone,
                None,
                0.0,
                WICBitmapPaletteTypeCustom,
            )
            .ok()?;
        let mut w = 0_u32;
        let mut h = 0_u32;
        converter.GetSize(&mut w, &mut h).ok()?;
        if w == 0 || h == 0 {
            return None;
        }
        let stride = w * 4;
        let mut pixels = vec![0_u8; (stride * h) as usize];
        converter.CopyPixels(std::ptr::null(), stride, &mut pixels).ok()?;

        let props = D2D1_BITMAP_PROPERTIES {
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            dpiX: 96.0,
            dpiY: 96.0,
        };
        rt.CreateBitmap(
            D2D_SIZE_U { width: w, height: h },
            Some(pixels.as_ptr() as *const _),
            stride,
            &props,
        )
        .ok()
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct LogicalRect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl LogicalRect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    pub fn contains(self, px: f32, py: f32) -> bool {
        px >= self.x && px <= self.x + self.w && py >= self.y && py <= self.y + self.h
    }

    pub fn to_d2d(self) -> D2D_RECT_F {
        D2D_RECT_F {
            left: self.x,
            top: self.y,
            right: self.x + self.w.max(0.0),
            bottom: self.y + self.h.max(0.0),
        }
    }
}

pub(crate) fn fill_rect(rt: &ID2D1HwndRenderTarget, r: LogicalRect, color: D2D1_COLOR_F) {
    unsafe {
        if let Ok(brush) = rt.CreateSolidColorBrush(&color, None) {
            rt.FillRectangle(&r.to_d2d(), &brush);
        }
    }
}

pub(crate) fn fill_rounded(rt: &ID2D1HwndRenderTarget, r: LogicalRect, radius: f32, color: D2D1_COLOR_F) {
    unsafe {
        if let Ok(brush) = rt.CreateSolidColorBrush(&color, None) {
            let rr = D2D1_ROUNDED_RECT {
                rect: r.to_d2d(),
                radiusX: radius,
                radiusY: radius,
            };
            rt.FillRoundedRectangle(&rr, &brush);
        }
    }
}

pub(crate) fn draw_rounded(
    rt: &ID2D1HwndRenderTarget,
    r: LogicalRect,
    radius: f32,
    stroke: f32,
    color: D2D1_COLOR_F,
) {
    unsafe {
        if let Ok(brush) = rt.CreateSolidColorBrush(&color, None) {
            let rr = D2D1_ROUNDED_RECT {
                rect: r.to_d2d(),
                radiusX: radius,
                radiusY: radius,
            };
            rt.DrawRoundedRectangle(&rr, &brush, stroke, None);
        }
    }
}


fn tab_shape_path(f: &D2dFactorySet, r: LogicalRect, r_top: f32, r_bottom: f32, flare: f32) -> Option<ID2D1PathGeometry> {
    let tp = r_top.min(r.h * 0.5).min(r.w * 0.5);
    let rb = r_bottom.min(r.h * 0.5).min(r.w * 0.5);
    unsafe {
        let path = f.d2d.CreatePathGeometry().ok()?;
        let sink = path.Open().ok()?;
        let pt = |x: f32, y: f32| windows_numerics::Vector2 { X: x, Y: y };
        let arc = |x: f32, y: f32, rad: f32| D2D1_ARC_SEGMENT {
            point: pt(x, y),
            size: D2D_SIZE_F { width: rad, height: rad },
            rotationAngle: 0.0,
            sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
            arcSize: D2D1_ARC_SIZE_SMALL,
        };
        sink.BeginFigure(pt(r.x + tp, r.y), D2D1_FIGURE_BEGIN_FILLED);
        sink.AddLine(pt(r.x + r.w - tp, r.y));
        let a1 = arc(r.x + r.w, r.y + tp, tp);
        sink.AddArc(&a1);
        sink.AddLine(pt(r.x + r.w + flare, r.y + r.h - rb));
        let a2 = arc(r.x + r.w + flare - rb, r.y + r.h, rb);
        sink.AddArc(&a2);
        sink.AddLine(pt(r.x - flare + rb, r.y + r.h));
        let a3 = arc(r.x - flare, r.y + r.h - rb, rb);
        sink.AddArc(&a3);
        sink.AddLine(pt(r.x, r.y + tp));
        let a4 = arc(r.x + tp, r.y, tp);
        sink.AddArc(&a4);
        sink.EndFigure(D2D1_FIGURE_END_CLOSED);
        let _ = sink.Close();
        drop(sink);
        Some(path)
    }
}

pub(crate) fn fill_tab_shape(f: &D2dFactorySet, rt: &ID2D1HwndRenderTarget, r: LogicalRect, r_top: f32, r_bottom: f32, flare: f32, color: D2D1_COLOR_F) {
    unsafe {
        if let (Ok(brush), Some(path)) = (rt.CreateSolidColorBrush(&color, None), tab_shape_path(f, r, r_top, r_bottom, flare)) {
            rt.FillGeometry(&path, &brush, None);
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_tab_shape(f: &D2dFactorySet, rt: &ID2D1HwndRenderTarget, r: LogicalRect, r_top: f32, r_bottom: f32, flare: f32, stroke: f32, color: D2D1_COLOR_F) {
    unsafe {
        if let (Ok(brush), Some(path)) = (rt.CreateSolidColorBrush(&color, None), tab_shape_path(f, r, r_top, r_bottom, flare)) {
            rt.DrawGeometry(&path, &brush, stroke, None);
        }
    }
}

pub(crate) fn draw_line(
    rt: &ID2D1HwndRenderTarget,
    x1: f32,
    y1: f32,
    x2: f32,
    y2: f32,
    stroke: f32,
    color: D2D1_COLOR_F,
) {
    unsafe {
        if let Ok(brush) = rt.CreateSolidColorBrush(&color, None) {
            rt.DrawLine(
                windows_numerics::Vector2 { X: x1, Y: y1 },
                windows_numerics::Vector2 { X: x2, Y: y2 },
                &brush,
                stroke,
                None,
            );
        }
    }
}

pub(crate) fn draw_text(
    rt: &ID2D1HwndRenderTarget,
    fmt: &IDWriteTextFormat,
    text: &str,
    r: LogicalRect,
    color: D2D1_COLOR_F,
    align: TextAlign,
) {
    if text.is_empty() || r.w <= 1.0 || r.h <= 1.0 {
        return;
    }
    let wide: Vec<u16> = text.encode_utf16().collect();
    unsafe {
        let d_align = match align {
            TextAlign::Left => DWRITE_TEXT_ALIGNMENT_LEADING,
            TextAlign::Center => DWRITE_TEXT_ALIGNMENT_CENTER,
            TextAlign::Right => DWRITE_TEXT_ALIGNMENT_TRAILING,
        };
        let _ = fmt.SetTextAlignment(d_align);
        if let Ok(brush) = rt.CreateSolidColorBrush(&color, None) {
            rt.DrawText(
                &wide,
                fmt,
                &r.to_d2d(),
                &brush,
                D2D1_DRAW_TEXT_OPTIONS_CLIP,
                DWRITE_MEASURING_MODE_NATURAL,
            );
        }
    }
}

pub(crate) fn draw_bitmap_rect(rt: &ID2D1HwndRenderTarget, bmp: &ID2D1Bitmap, r: LogicalRect) {
    let rect = r.to_d2d();
    unsafe {
        rt.DrawBitmap(
            bmp,
            Some(&rect),
            1.0,
            windows::Win32::Graphics::Direct2D::D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
            None,
        );
    }
}

pub(crate) fn measure_text_width(dwrite: &IDWriteFactory, fmt: &IDWriteTextFormat, text: &str) -> f32 {
    if text.is_empty() {
        return 0.0;
    }
    let wide: Vec<u16> = text.encode_utf16().collect();
    unsafe {
        if let Ok(layout) = dwrite.CreateTextLayout(&wide, fmt, 2000.0, 40.0) {
            let mut metrics = Default::default();
            if layout.GetMetrics(&mut metrics).is_ok() {
                return metrics.widthIncludingTrailingWhitespace;
            }
        }
    }
    text.len() as f32 * 7.0
}

pub(crate) fn measure_wrapped_text_height(
    dwrite: &IDWriteFactory,
    fmt: &IDWriteTextFormat,
    text: &str,
    max_width: f32,
) -> f32 {
    if text.is_empty() || max_width <= 1.0 {
        return 0.0;
    }
    let wide: Vec<u16> = text.encode_utf16().collect();
    unsafe {
        if let Ok(layout) = dwrite.CreateTextLayout(&wide, fmt, max_width, 2000.0) {
            let mut metrics = Default::default();
            if layout.GetMetrics(&mut metrics).is_ok() {
                return metrics.height.max(18.0);
            }
        }
    }
    20.0
}

/// Ensures `ManuallyDrop` wrappers aren't needed externally by giving clean DPI scaling helpers.
pub(crate) fn dip_to_px(dip: f32, dpi: u32) -> i32 {
    ((dip * dpi as f32) / 96.0).round() as i32
}

pub(crate) fn px_to_dip(px: i32, dpi: u32) -> f32 {
    (px as f32 * 96.0) / dpi.max(96) as f32
}

pub(crate) fn arrow_cursor() -> windows::Win32::UI::WindowsAndMessaging::HCURSOR {
    unsafe {
        windows::Win32::UI::WindowsAndMessaging::LoadCursorW(
            None,
            windows::Win32::UI::WindowsAndMessaging::IDC_ARROW,
        )
        .unwrap_or_default()
    }
}

pub(crate) fn set_pointer_cursor(hand: bool) {
    unsafe {
        let id = if hand {
            windows::Win32::UI::WindowsAndMessaging::IDC_HAND
        } else {
            windows::Win32::UI::WindowsAndMessaging::IDC_ARROW
        };
        if let Ok(cur) = windows::Win32::UI::WindowsAndMessaging::LoadCursorW(None, id) {
            windows::Win32::UI::WindowsAndMessaging::SetCursor(Some(cur));
        }
    }
}

#[allow(dead_code)]
fn _keep_types(_: ManuallyDrop<u8>) {}

unsafe extern "system" fn silent_edit_subclass_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _subclass_id: usize,
    _ref_data: usize,
) -> LRESULT {
    if msg == WM_CHAR && matches!(wparam.0, 0x09 | 0x0D | 0x1B) {
        return LRESULT(0);
    }
    DefSubclassProc(hwnd, msg, wparam, lparam)
}

/// Suppresses the default Windows `MessageBeep` (`ding`) on Enter/Esc/Tab inside single-line `EDIT` boxes.
pub(crate) unsafe fn attach_silent_edit_subclass(ed: HWND) {
    if !ed.is_invalid() {
        let _ = SetWindowSubclass(ed, Some(silent_edit_subclass_proc), 99, 0);
    }
}
