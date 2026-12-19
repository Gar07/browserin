use super::*;
use super::super::*;
use super::super::filter::*;
use super::super::widgets::*;
use super::super::widgets2::*;

use super::monitor_dns;
use super::monitor_info;
use super::monitor_passwords;
use super::monitor_settings_a;
use super::monitor_settings_b;

#[allow(clippy::too_many_arguments)]
pub(super) fn paint_body_monitor(
    rt: &ID2D1HwndRenderTarget,
    f: &D2dFactorySet,
    pal: ThemePalette,
    area: LogicalRect,
    body_hover: Option<(f32, f32)>,
    data: &DrawerSnapshot,
    x: f32,
    card_w: f32,
    scroll_top: f32,
    clip_bottom: f32,
    hits: &mut Vec<DrawerHit>,
    tooltips: &mut Vec<DrawerTooltip>,
    mut y: f32,
    mut unscroll_h: f32,
) -> (f32, f32) {
    let clip_bottom = area.y + area.h;
    let profile_target = data
        .monitor_dns_profile_id
        .as_deref()
        .and_then(|pid| data.profiles.iter().find(|p| p.id == pid))
        .or_else(|| data.profiles.iter().find(|p| p.is_default))
        .or_else(|| data.profiles.first());

    match data.monitor_subtab {
        MonitorSubTab::Info => {
            let (r_y, r_unscroll_h) = monitor_info::paint_monitor_info(rt, f, pal, body_hover, data, x, card_w, scroll_top, clip_bottom, &mut hits, &mut tooltips, y, unscroll_h);
            y = r_y;
            unscroll_h = r_unscroll_h;
        }
        MonitorSubTab::Settings => {
            let (r_y, r_unscroll_h) = monitor_settings_a::paint_monitor_settings_a(rt, f, pal, body_hover, data, x, card_w, scroll_top, clip_bottom, &mut hits, &mut tooltips, y, unscroll_h);
            y = r_y;
            unscroll_h = r_unscroll_h;
            let (r_y, r_unscroll_h) = monitor_settings_b::paint_monitor_settings_b1(rt, f, pal, body_hover, data, x, card_w, scroll_top, clip_bottom, &mut hits, &mut tooltips, y, unscroll_h);
            y = r_y;
            unscroll_h = r_unscroll_h;
            let (r_y, r_unscroll_h) = monitor_settings_b::paint_monitor_settings_b2(rt, f, pal, body_hover, data, x, card_w, scroll_top, clip_bottom, &mut hits, &mut tooltips, y, unscroll_h);
            y = r_y;
            unscroll_h = r_unscroll_h;
        }
        MonitorSubTab::Dns => {
            unscroll_h = monitor_dns::paint_monitor_dns(rt, f, pal, body_hover, data, x, card_w, scroll_top, clip_bottom, &mut hits, &mut tooltips, profile_target, y, unscroll_h);
        }
        MonitorSubTab::Passwords => {
            unscroll_h = monitor_passwords::paint_monitor_passwords(rt, f, pal, body_hover, data, x, card_w, scroll_top, clip_bottom, &mut hits, profile_target, y, unscroll_h);
        }
    }
    (y, unscroll_h)
}
