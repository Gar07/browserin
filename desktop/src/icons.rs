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
pub(crate) enum IconKind {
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


mod paths;
mod render_parse;
use render_parse::draw_svg_path;
#[cfg(test)]
use render_parse::{parse_svg_ops, SvgOp};
use paths::{shapes_for, SvgShape};

pub(crate) fn draw_icon(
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