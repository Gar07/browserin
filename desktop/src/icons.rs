//! Crisp DPI-independent Direct2D vector icons rendered from canonical `24x24`
//! SVG paths & geometric primitives (no external font or CDN dependency).

use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_BEZIER_SEGMENT, D2D1_COLOR_F, D2D1_FIGURE_BEGIN_FILLED, D2D1_FIGURE_BEGIN_HOLLOW,
    D2D1_FIGURE_END_CLOSED, D2D1_FIGURE_END_OPEN, D2D_RECT_F, D2D_SIZE_F,
};
use windows::Win32::Graphics::Direct2D::{
    ID2D1HwndRenderTarget, D2D1_ARC_SEGMENT, D2D1_ARC_SIZE_LARGE, D2D1_ARC_SIZE_SMALL,
    D2D1_ELLIPSE, D2D1_ROUNDED_RECT, D2D1_SWEEP_DIRECTION_CLOCKWISE,
    D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE,
};
use windows_numerics::Vector2;

use crate::d2d::{D2dFactorySet, LogicalRect};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum IconKind {
    Plus,
    Xmark,
    ArrowLeft,
    ArrowRight,
    Reload,
    House,
    ChevronDown,
    Download,
    Code,
    Trash,
    Lock,
    Warning,
    Compass,
    History,
    Search,
    UserShield,
    Users,
    Sliders,
    Layers,
    Moon,
    Volume,
    VolumeMute,
    Pin,
    Update,
    Minimize,
    Maximize,
    Restore,
    Globe,
    MoreVert,
    ResponsiveSplit,
    Toolbox,
    Smartphone,
    RotateCw,
    Keyboard,
    MapPin,
    ShieldCheck,
    ShieldOff,
    Check,
    Star,
    StarFilled,
    Bookmark,
    Folder,
    FilePdf,
    Image,
    Video,
    Audio,
    Info,
    Sparkles,
}

#[derive(Clone, Copy)]
enum SvgShape {
    Path(&'static str),
    FilledPath(&'static str),
    Circle { cx: f32, cy: f32, r: f32, filled: bool },
    Rect { x: f32, y: f32, w: f32, h: f32, rx: f32 },
}

fn shapes_for(kind: IconKind) -> &'static [SvgShape] {
    use SvgShape::*;
    match kind {
        IconKind::Plus => &[Path("M5 12h14 M12 5v14")],
        IconKind::Xmark => &[Path("M18 6 6 18 M6 6l12 12")],
        IconKind::ArrowLeft => &[Path("M12 19l-7-7 7-7 M19 12H5")],
        IconKind::ArrowRight => &[Path("M5 12h14 M12 5l7 7-7 7")],
        IconKind::Reload => &[Path(
            "M21 12a9 9 0 1 1-9-9c2.52 0 4.93 1 6.74 2.74L21 8 M21 3v5h-5",
        )],
        IconKind::History => &[Path(
            "M3 12a9 9 0 1 0 9-9 9.75 9.75 0 0 0-6.74 2.74L3 8 M3 3v5h5 M12 7v5l4 2",
        )],
        IconKind::House => &[Path(
            "M15 21v-8a1 1 0 0 0-1-1h-4a1 1 0 0 0-1 1v8 M3 10a2 2 0 0 1 .709-1.528l7-5.999a2 2 0 0 1 2.582 0l7 5.999A2 2 0 0 1 21 10v9a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z",
        )],
        IconKind::ChevronDown => &[Path("M6 9l6 6 6-6")],
        IconKind::Download => &[Path(
            "M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4 M7 10l5 5 5-5 M12 15V3",
        )],
        IconKind::Code => &[Path("M18 16l4-4-4-4 M6 8l-4 4 4 4 M14.5 4l-5 16")],
        IconKind::Trash => &[Path(
            "M3 6h18 M19 6v14c0 1-1 2-2 2H7c-1 0-2-1-2-2V6 M8 6V4c0-1 1-2 2-2h4c1 0 2 1 2 2v2 M10 11v6 M14 11v6",
        )],
        IconKind::Lock => &[
            Rect { x: 3.0, y: 11.0, w: 18.0, h: 11.0, rx: 2.0 },
            Path("M7 11V7a5 5 0 0 1 10 0v4"),
        ],
        IconKind::Warning => &[Path(
            "M21.73 18l-8-14a2 2 0 0 0-3.48 0l-8 14A2 2 0 0 0 4 21h16a2 2 0 0 0 1.73-3 M12 9v4 M12 17h.01",
        )],
        IconKind::Compass => &[
            Circle { cx: 12.0, cy: 12.0, r: 10.0, filled: false },
            Path("M16.24 7.76l-1.804 5.411a2 2 0 0 1-1.265 1.265L7.76 16.24l1.804-5.411a2 2 0 0 1 1.265-1.265z"),
        ],
        IconKind::Globe => &[
            Circle { cx: 12.0, cy: 12.0, r: 10.0, filled: false },
            Path("M12 2a14.5 14.5 0 0 0 0 20 14.5 14.5 0 0 0 0-20 M2 12h20"),
        ],
        IconKind::Search => &[
            Circle { cx: 11.0, cy: 11.0, r: 8.0, filled: false },
            Path("M21 21l-4.35-4.35"),
        ],
        IconKind::UserShield => &[
            Circle { cx: 12.0, cy: 8.0, r: 4.5, filled: false },
            Path("M20 21a8 8 0 0 0-16 0"),
        ],
        IconKind::Users => &[
            Path("M17 21v-2a4 4 0 0 0-4-4H5a4 4 0 0 0-4 4v2 M23 21v-2a4 4 0 0 0-3-3.87 M16 3.13a4 4 0 0 1 0 7.75"),
            Circle { cx: 9.0, cy: 7.0, r: 4.0, filled: false },
        ],
        IconKind::Sliders => &[Path(
            "M21 4h-7 M10 4H3 M21 12h-9 M8 12H3 M21 20h-5 M12 20H3 M14 2v4 M8 10v4 M16 18v4",
        )],
        IconKind::Layers => &[Path(
            "M12.83 2.18a2 2 0 0 0-1.66 0L2.6 6.08a1 1 0 0 0 0 1.83l8.58 3.91a2 2 0 0 0 1.66 0l8.58-3.9a1 1 0 0 0 0-1.83z M2 12a1 1 0 0 0 .58.91l8.6 3.91a2 2 0 0 0 1.65 0l8.58-3.9A1 1 0 0 0 22 12 M2 17a1 1 0 0 0 .58.91l8.6 3.91a2 2 0 0 0 1.65 0l8.58-3.9A1 1 0 0 0 22 17",
        )],
        IconKind::Moon => &[Path("M12 3a6 6 0 0 0 9 9 9 9 0 1 1-9-9Z")],
        IconKind::Volume => &[Path(
            "M11 4.702a.705.705 0 0 0-1.203-.498L6.413 7.587A1.4 1.4 0 0 1 5.416 8H3a1 1 0 0 0-1 1v6a1 1 0 0 0 1 1h2.416a1.4 1.4 0 0 1 .997.413l3.383 3.384A.705.705 0 0 0 11 19.298z M16 9a5 5 0 0 1 0 6 M19.364 18.364a9 9 0 0 0 0-12.728",
        )],
        IconKind::VolumeMute => &[Path(
            "M11 4.702a.705.705 0 0 0-1.203-.498L6.413 7.587A1.4 1.4 0 0 1 5.416 8H3a1 1 0 0 0-1 1v6a1 1 0 0 0 1 1h2.416a1.4 1.4 0 0 1 .997.413l3.383 3.384A.705.705 0 0 0 11 19.298z M22 9l-6 6 M16 9l6 6",
        )],
        IconKind::Pin => &[Path(
            "M12 17v5 M9 10.76a2 2 0 0 1-1.11 1.79l-1.78.9A2 2 0 0 0 5 15.24V16a1 1 0 0 0 1 1h12a1 1 0 0 0 1-1v-.76a2 2 0 0 0-1.11-1.79l-1.78-.9A2 2 0 0 1 15 10.76V7a1 1 0 0 1 1-1 2 2 0 0 0 0-4H8a2 2 0 0 0 0 4 1 1 0 0 1 1 1z",
        )],
        IconKind::Update => &[
            Circle { cx: 12.0, cy: 12.0, r: 10.0, filled: false },
            Path("M16 12l-4-4-4 4 M12 16V8"),
        ],
        IconKind::Minimize => &[Path("M5 12h14")],
        IconKind::Maximize => &[Rect { x: 5.0, y: 5.0, w: 14.0, h: 14.0, rx: 1.5 }],
        IconKind::Restore => &[
            Rect { x: 5.0, y: 8.5, w: 10.5, h: 10.5, rx: 1.2 },
            Path("M8.5 8.5V5H19v10.5h-3.5"),
        ],
        IconKind::MoreVert => &[
            Circle { cx: 12.0, cy: 5.0, r: 1.35, filled: true },
            Circle { cx: 12.0, cy: 12.0, r: 1.35, filled: true },
            Circle { cx: 12.0, cy: 19.0, r: 1.35, filled: true },
        ],
        IconKind::ResponsiveSplit => &[
            Rect { x: 2.0, y: 4.0, w: 12.5, h: 9.5, rx: 1.5 },
            Path("M5.5 17.5h5.5 M8.25 13.5v4 M18.75 16h1"),
            Rect { x: 16.5, y: 6.0, w: 5.5, h: 12.0, rx: 1.2 },
        ],
        IconKind::Toolbox => &[
            Rect { x: 3.0, y: 7.0, w: 18.0, h: 13.0, rx: 2.0 },
            Path("M8 7V5a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2v2 M3 12h18 M9 12v2 M15 12v2"),
        ],
        IconKind::Smartphone => &[
            Rect { x: 5.0, y: 2.0, w: 14.0, h: 20.0, rx: 2.2 },
            Path("M10 18h4"),
        ],
        IconKind::RotateCw => &[Path(
            "M21 12a9 9 0 1 1-9-9c2.52 0 4.93 1 6.74 2.74L21 8 M21 3v5h-5",
        )],
        IconKind::Keyboard => &[
            Rect { x: 2.0, y: 4.0, w: 20.0, h: 16.0, rx: 2.0 },
            Path("M6 8h.01 M10 8h.01 M14 8h.01 M18 8h.01 M6 12h.01 M10 12h.01 M14 12h.01 M18 12h.01 M7 16h10"),
        ],
        IconKind::MapPin => &[
            Path("M20 10c0 6-8 12-8 12s-8-6-8-12a8 8 0 0 1 16 0Z"),
            Circle { cx: 12.0, cy: 10.0, r: 3.0, filled: false },
        ],
        IconKind::ShieldCheck => &[Path(
            "M12 22 c4 -2 8 -5.5 8 -10 V5 l-8 -3 l-8 3 v7 c0 4.5 4 8 8 10 M9 12 l2 2 l4 -4",
        )],
        IconKind::ShieldOff => &[Path(
            "M12 22 c4 -2 8 -5.5 8 -10 V5 l-8 -3 l-8 3 v7 c0 4.5 4 8 8 10 M9.5 9.5 l5 5 M14.5 9.5 l-5 5",
        )],
        IconKind::Check => &[Path("M5 12.5l4.5 4.5L19 7")],
        IconKind::Star => &[Path(
            "M12 2.5l2.9 5.9 6.5.9-4.7 4.6 1.1 6.5L12 17.3l-5.8 3.1 1.1-6.5-4.7-4.6 6.5-.9Z",
        )],
        IconKind::StarFilled => &[FilledPath(
            "M12 2.5l2.9 5.9 6.5.9-4.7 4.6 1.1 6.5L12 17.3l-5.8 3.1 1.1-6.5-4.7-4.6 6.5-.9Z",
        )],
        IconKind::Bookmark => &[Path(
            "M6 3.5h12a1 1 0 0 1 1 1v16.5l-7-4-7 4V4.5a1 1 0 0 1 1-1Z",
        )],
        IconKind::Folder => &[Path(
            "M3 6a2 2 0 0 1 2-2h4.2l2 2.2H19a2 2 0 0 1 2 2V18a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V6Z",
        )],
        IconKind::FilePdf => &[Path(
            "M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8Z M14 2v6h6 M8 13h8 M8 17h5",
        )],
        IconKind::Image => &[
            Rect { x: 3.0, y: 3.0, w: 18.0, h: 18.0, rx: 2.0 },
            Circle { cx: 8.5, cy: 8.5, r: 1.5, filled: false },
            Path("M21 15l-5-5L5 21"),
        ],
        IconKind::Video => &[
            Rect { x: 2.0, y: 6.0, w: 14.0, h: 12.0, rx: 2.0 },
            Path("M22 7l-6 4 6 4V7Z"),
        ],
        IconKind::Audio => &[
            Circle { cx: 7.5, cy: 17.5, r: 2.5, filled: false },
            Circle { cx: 17.5, cy: 15.5, r: 2.5, filled: false },
            Path("M10 17.5V5l10-2v12.5"),
        ],
        IconKind::Info => &[
            Circle { cx: 12.0, cy: 12.0, r: 10.0, filled: false },
            Path("M12 16v-4"),
            Circle { cx: 12.0, cy: 8.0, r: 1.0, filled: true },
        ],
        IconKind::Sparkles => &[
            FilledPath("M11 3l1.7 4.8L17.5 9.5l-4.8 1.7L11 16l-1.7-4.8L4.5 9.5l4.8-1.7L11 3z"),
            FilledPath("M18.5 14.5l.8 2.2 2.2.8-2.2.8-.8 2.2-.8-2.2-2.2-.8 2.2-.8.8-2.2z"),
        ],
    }
}

pub fn draw_icon(
    f: &D2dFactorySet,
    rt: &ID2D1HwndRenderTarget,
    kind: IconKind,
    rect: LogicalRect,
    size: f32,
    color: D2D1_COLOR_F,
) {
    let ox = rect.x + (rect.w - size) * 0.5;
    let oy = rect.y + (rect.h - size) * 0.5;
    let scale = size / 24.0;
    let sw = (scale * 2.0).clamp(1.2, 2.2);
    let ss = Some(&f.round_stroke);

    unsafe {
        let Ok(brush) = rt.CreateSolidColorBrush(&color, None) else {
            return;
        };

        for shape in shapes_for(kind) {
            match *shape {
                SvgShape::Circle { cx, cy, r, filled } => {
                    let ell = D2D1_ELLIPSE {
                        point: Vector2 {
                            X: ox + cx * scale,
                            Y: oy + cy * scale,
                        },
                        radiusX: r * scale,
                        radiusY: r * scale,
                    };
                    if filled {
                        rt.FillEllipse(&ell, &brush);
                    } else {
                        rt.DrawEllipse(&ell, &brush, sw, ss);
                    }
                }
                SvgShape::Rect { x, y, w, h, rx } => {
                    let rr = D2D1_ROUNDED_RECT {
                        rect: D2D_RECT_F {
                            left: ox + x * scale,
                            top: oy + y * scale,
                            right: ox + (x + w) * scale,
                            bottom: oy + (y + h) * scale,
                        },
                        radiusX: rx * scale,
                        radiusY: rx * scale,
                    };
                    rt.DrawRoundedRectangle(&rr, &brush, sw, ss);
                }
                SvgShape::Path(d) => {
                    draw_svg_path(f, rt, &brush, sw, d, ox, oy, scale, false);
                }
                SvgShape::FilledPath(d) => {
                    draw_svg_path(f, rt, &brush, sw, d, ox, oy, scale, true);
                }
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum SvgOp {
    MoveTo(f32, f32),
    LineTo(f32, f32),
    CubicTo(f32, f32, f32, f32, f32, f32),
    ArcTo {
        rx: f32,
        ry: f32,
        rot: f32,
        large: bool,
        sweep: bool,
        x: f32,
        y: f32,
    },
    Close,
}

fn skip_ws_comma(b: &[u8], i: &mut usize) {
    while *i < b.len() && (b[*i].is_ascii_whitespace() || b[*i] == b',') {
        *i += 1;
    }
}

fn has_number_ahead(b: &[u8], mut i: usize) -> bool {
    skip_ws_comma(b, &mut i);
    i < b.len() && (b[i].is_ascii_digit() || b[i] == b'+' || b[i] == b'-' || b[i] == b'.')
}

fn next_number(b: &[u8], i: &mut usize) -> Option<f32> {
    skip_ws_comma(b, i);
    if *i >= b.len() {
        return None;
    }
    let start = *i;
    if b[*i] == b'+' || b[*i] == b'-' {
        *i += 1;
    }
    let mut seen_digit = false;
    while *i < b.len() && b[*i].is_ascii_digit() {
        seen_digit = true;
        *i += 1;
    }
    if *i < b.len() && b[*i] == b'.' {
        *i += 1;
        while *i < b.len() && b[*i].is_ascii_digit() {
            seen_digit = true;
            *i += 1;
        }
    }
    if !seen_digit {
        *i = start;
        return None;
    }
    if *i < b.len() && (b[*i] == b'e' || b[*i] == b'E') {
        let exp_pos = *i;
        *i += 1;
        if *i < b.len() && (b[*i] == b'+' || b[*i] == b'-') {
            *i += 1;
        }
        let mut exp_digits = false;
        while *i < b.len() && b[*i].is_ascii_digit() {
            exp_digits = true;
            *i += 1;
        }
        if !exp_digits {
            *i = exp_pos;
        }
    }
    std::str::from_utf8(&b[start..*i]).ok()?.parse::<f32>().ok()
}

fn next_flag(b: &[u8], i: &mut usize) -> Option<bool> {
    skip_ws_comma(b, i);
    if *i >= b.len() {
        return None;
    }
    match b[*i] {
        b'0' => {
            *i += 1;
            Some(false)
        }
        b'1' => {
            *i += 1;
            Some(true)
        }
        _ => None,
    }
}

fn parse_svg_ops(d: &str) -> Vec<SvgOp> {
    let b = d.as_bytes();
    let mut i = 0;
    let mut cmd = b' ';
    let mut cur = (0.0_f32, 0.0_f32);
    let mut sub_start = (0.0_f32, 0.0_f32);
    let mut last_cubic_ctrl: Option<(f32, f32)> = None;
    let mut ops = Vec::new();

    loop {
        skip_ws_comma(b, &mut i);
        if i >= b.len() {
            break;
        }
        if b[i].is_ascii_alphabetic() {
            cmd = b[i];
            i += 1;
            if cmd == b'Z' || cmd == b'z' {
                ops.push(SvgOp::Close);
                cur = sub_start;
                continue;
            }
        } else if !has_number_ahead(b, i) {
            break;
        }

        let rel = cmd.is_ascii_lowercase();
        let abs = |x: f32, y: f32, base: (f32, f32)| -> (f32, f32) {
            if rel {
                (base.0 + x, base.1 + y)
            } else {
                (x, y)
            }
        };

        match cmd {
            b'M' | b'm' => {
                let (Some(x), Some(y)) = (next_number(b, &mut i), next_number(b, &mut i)) else {
                    break;
                };
                cur = abs(x, y, cur);
                sub_start = cur;
                last_cubic_ctrl = None;
                ops.push(SvgOp::MoveTo(cur.0, cur.1));
                // Subsequent coordinate pairs after M/m are implicit L/l in SVG spec
                cmd = if rel { b'l' } else { b'L' };
            }
            b'L' | b'l' => {
                let (Some(x), Some(y)) = (next_number(b, &mut i), next_number(b, &mut i)) else {
                    break;
                };
                cur = abs(x, y, cur);
                last_cubic_ctrl = None;
                ops.push(SvgOp::LineTo(cur.0, cur.1));
            }
            b'H' | b'h' => {
                let Some(x) = next_number(b, &mut i) else { break };
                cur.0 = if rel { cur.0 + x } else { x };
                last_cubic_ctrl = None;
                ops.push(SvgOp::LineTo(cur.0, cur.1));
            }
            b'V' | b'v' => {
                let Some(y) = next_number(b, &mut i) else { break };
                cur.1 = if rel { cur.1 + y } else { y };
                last_cubic_ctrl = None;
                ops.push(SvgOp::LineTo(cur.0, cur.1));
            }
            b'C' | b'c' => {
                let (Some(x1), Some(y1), Some(x2), Some(y2), Some(x), Some(y)) = (
                    next_number(b, &mut i),
                    next_number(b, &mut i),
                    next_number(b, &mut i),
                    next_number(b, &mut i),
                    next_number(b, &mut i),
                    next_number(b, &mut i),
                ) else {
                    break;
                };
                let c1 = abs(x1, y1, cur);
                let c2 = abs(x2, y2, cur);
                cur = abs(x, y, cur);
                last_cubic_ctrl = Some(c2);
                ops.push(SvgOp::CubicTo(c1.0, c1.1, c2.0, c2.1, cur.0, cur.1));
            }
            b'S' | b's' => {
                let (Some(x2), Some(y2), Some(x), Some(y)) = (
                    next_number(b, &mut i),
                    next_number(b, &mut i),
                    next_number(b, &mut i),
                    next_number(b, &mut i),
                ) else {
                    break;
                };
                let c1 = match last_cubic_ctrl {
                    Some((lx, ly)) => (2.0 * cur.0 - lx, 2.0 * cur.1 - ly),
                    None => cur,
                };
                let c2 = abs(x2, y2, cur);
                cur = abs(x, y, cur);
                last_cubic_ctrl = Some(c2);
                ops.push(SvgOp::CubicTo(c1.0, c1.1, c2.0, c2.1, cur.0, cur.1));
            }
            b'A' | b'a' => {
                let (Some(rx), Some(ry), Some(rot), Some(large), Some(sweep), Some(x), Some(y)) = (
                    next_number(b, &mut i),
                    next_number(b, &mut i),
                    next_number(b, &mut i),
                    next_flag(b, &mut i),
                    next_flag(b, &mut i),
                    next_number(b, &mut i),
                    next_number(b, &mut i),
                ) else {
                    break;
                };
                cur = abs(x, y, cur);
                last_cubic_ctrl = None;
                ops.push(SvgOp::ArcTo {
                    rx,
                    ry,
                    rot,
                    large,
                    sweep,
                    x: cur.0,
                    y: cur.1,
                });
            }
            _ => break,
        }
    }
    ops
}

#[allow(clippy::too_many_arguments)]
unsafe fn draw_svg_path(
    f: &D2dFactorySet,
    rt: &ID2D1HwndRenderTarget,
    brush: &windows::Win32::Graphics::Direct2D::ID2D1SolidColorBrush,
    sw: f32,
    d: &str,
    ox: f32,
    oy: f32,
    scale: f32,
    filled: bool,
) {
    let ops = parse_svg_ops(d);
    if ops.is_empty() {
        return;
    }
    let Ok(geo) = f.d2d.CreatePathGeometry() else {
        return;
    };
    let Ok(sink) = geo.Open() else {
        return;
    };
    let pt = |x: f32, y: f32| Vector2 {
        X: ox + x * scale,
        Y: oy + y * scale,
    };

    let mut figure_open = false;
    for op in ops {
        match op {
            SvgOp::MoveTo(x, y) => {
                if figure_open {
                    sink.EndFigure(D2D1_FIGURE_END_OPEN);
                }
                sink.BeginFigure(
                    pt(x, y),
                    if filled { D2D1_FIGURE_BEGIN_FILLED } else { D2D1_FIGURE_BEGIN_HOLLOW },
                );
                figure_open = true;
            }
            SvgOp::LineTo(x, y) => {
                if figure_open {
                    sink.AddLine(pt(x, y));
                }
            }
            SvgOp::CubicTo(x1, y1, x2, y2, x, y) => {
                if figure_open {
                    sink.AddBezier(&D2D1_BEZIER_SEGMENT {
                        point1: pt(x1, y1),
                        point2: pt(x2, y2),
                        point3: pt(x, y),
                    });
                }
            }
            SvgOp::ArcTo { rx, ry, rot, large, sweep, x, y } => {
                if figure_open {
                    sink.AddArc(&D2D1_ARC_SEGMENT {
                        point: pt(x, y),
                        size: D2D_SIZE_F {
                            width: rx * scale,
                            height: ry * scale,
                        },
                        rotationAngle: rot,
                        sweepDirection: if sweep {
                            D2D1_SWEEP_DIRECTION_CLOCKWISE
                        } else {
                            D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE
                        },
                        arcSize: if large {
                            D2D1_ARC_SIZE_LARGE
                        } else {
                            D2D1_ARC_SIZE_SMALL
                        },
                    });
                }
            }
            SvgOp::Close => {
                if figure_open {
                    sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                    figure_open = false;
                }
            }
        }
    }
    if figure_open {
        sink.EndFigure(D2D1_FIGURE_END_OPEN);
    }
    if sink.Close().is_ok() {
        if filled {
            rt.FillGeometry(&geo, brush, None);
        }
        rt.DrawGeometry(&geo, brush, sw, Some(&f.round_stroke));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_all_icon_svg_paths_cleanly() {
        let all = [
            IconKind::Plus,
            IconKind::Xmark,
            IconKind::ArrowLeft,
            IconKind::ArrowRight,
            IconKind::Reload,
            IconKind::House,
            IconKind::ChevronDown,
            IconKind::Download,
            IconKind::Code,
            IconKind::Trash,
            IconKind::Lock,
            IconKind::Warning,
            IconKind::Compass,
            IconKind::History,
            IconKind::Search,
            IconKind::UserShield,
            IconKind::Users,
            IconKind::Sliders,
            IconKind::Layers,
            IconKind::Moon,
            IconKind::Volume,
            IconKind::VolumeMute,
            IconKind::Pin,
            IconKind::Update,
            IconKind::Minimize,
            IconKind::Maximize,
            IconKind::Restore,
            IconKind::Globe,
            IconKind::MoreVert,
            IconKind::ResponsiveSplit,
            IconKind::Toolbox,
            IconKind::ShieldCheck,
            IconKind::ShieldOff,
            IconKind::Check,
            IconKind::Star,
            IconKind::StarFilled,
            IconKind::Bookmark,
            IconKind::Folder,
            IconKind::FilePdf,
            IconKind::Image,
            IconKind::Video,
            IconKind::Audio,
            IconKind::Info,
            IconKind::Sparkles,
        ];
        for kind in all {
            for shape in shapes_for(kind) {
                if let SvgShape::Path(d) | SvgShape::FilledPath(d) = shape {
                    let ops = parse_svg_ops(d);
                    assert!(!ops.is_empty(), "empty SVG ops for {kind:?}");
                    assert!(
                        matches!(ops[0], SvgOp::MoveTo(_, _)),
                        "path for {kind:?} must start with MoveTo"
                    );
                    assert!(
                        ops.iter().any(|op| !matches!(op, SvgOp::MoveTo(_, _))),
                        "path for {kind:?} must contain at least one draw command"
                    );
                }
            }
        }
    }

    #[test]
    fn tokenizes_compact_arc_flags_and_adjacent_decimals() {
        let ops = parse_svg_ops("M11 4.702a.705.705 0 0 0-1.203-.498");
        assert_eq!(ops.len(), 2);
        match ops[1] {
            SvgOp::ArcTo { rx, ry, large, sweep, x, y, .. } => {
                assert!((rx - 0.705).abs() < 1e-4);
                assert!((ry - 0.705).abs() < 1e-4);
                assert!(!large);
                assert!(!sweep);
                assert!((x - (11.0 - 1.203)).abs() < 1e-4);
                assert!((y - (4.702 - 0.498)).abs() < 1e-4);
            }
            _ => panic!("expected ArcTo"),
        }
    }
}
