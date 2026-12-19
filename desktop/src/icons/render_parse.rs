use super::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum SvgOp {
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

pub(super) fn parse_svg_ops(d: &str) -> Vec<SvgOp> {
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
pub(super) unsafe fn draw_svg_path(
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