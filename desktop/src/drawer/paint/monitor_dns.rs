use super::*;
use super::super::*;
use super::super::filter::*;
use super::super::widgets::*;
use super::super::widgets2::*;

#[allow(clippy::too_many_arguments)]
pub(super) fn paint_monitor_dns(
    rt: &ID2D1HwndRenderTarget,
    f: &D2dFactorySet,
    pal: ThemePalette,
    body_hover: Option<(f32, f32)>,
    data: &DrawerSnapshot,
    x: f32,
    card_w: f32,
    scroll_top: f32,
    clip_bottom: f32,
    hits: &mut Vec<DrawerHit>,
    tooltips: &mut Vec<DrawerTooltip>,
    profile_target: Option<&ProfileSummary>,
    y: f32,
    mut unscroll_h: f32,
) -> f32 {
    if let Some(prof) = profile_target {
        let dns_val = match prof.dns_mode {
            DnsMode::System => "Sistem",
            DnsMode::Cloudflare => "Cloudflare",
            DnsMode::Google => "Google",
            DnsMode::Quad9 => "Quad9",
            DnsMode::AdGuard => "AdGuard",
            DnsMode::Custom => "Custom URL",
        };
        let px_val = match prof.proxy_mode {
            ProxyMode::Direct => "Direct",
            ProxyMode::Http => "HTTP",
            ProxyMode::Socks5 => "SOCKS5",
        };
        let net_h = draw_setting_group_card(
            rt,
            f,
            pal,
            x,
            y,
            card_w,
            "Jaringan Profil",
            None,
            vec![
                SettingGroupRow {
                    label: "Profil Aktif",
                    tooltip_key: "net_prof",
                    tooltip: "Pilih profil persisten yang pengaturan DNS dan Proxy-nya ingin diatur.".into(),
                    value: prof.name.clone(),
                    badge_color: Some(&prof.color),
                    dropdown: DropdownKind::NetworkProfile,
                },
                SettingGroupRow {
                    label: "DNS (DoH)",
                    tooltip_key: "net_dns",
                    tooltip: "Atur DNS over HTTPS khusus profil ini tanpa mengubah DNS Windows.".into(),
                    value: dns_val.into(),
                    badge_color: None,
                    dropdown: DropdownKind::ProfileDns(prof.id.clone()),
                },
                SettingGroupRow {
                    label: "Proxy Profil",
                    tooltip_key: "net_proxy",
                    tooltip: "Arahkan lalu lintas WebView2, Download HTTP, dan .torrent profil ini lewat proxy.".into(),
                    value: px_val.into(),
                    badge_color: None,
                    dropdown: DropdownKind::ProfileProxy(prof.id.clone()),
                },
            ],
            scroll_top,
            clip_bottom,
            body_hover,
            &mut hits,
            &mut tooltips,
        );
        unscroll_h += net_h + 10.0;

        let info_y = y + net_h + 10.0;
        let info_card = LogicalRect::new(x, info_y, card_w, 86.0);
        if info_card.y + info_card.h >= scroll_top && info_card.y <= clip_bottom {
            fill_rounded(rt, info_card, 8.0, pal.surface_bg);
            draw_rounded(rt, info_card, 8.0, 1.0, pal.border);

            let endpoint = match prof.dns_mode {
                DnsMode::System => "DNS: Sistem (Windows)".to_string(),
                DnsMode::Custom => prof
                    .dns_template
                    .as_deref()
                    .filter(|s| !s.is_empty())
                    .map(|u| format!("DoH: {u}"))
                    .unwrap_or_else(|| "DoH Custom belum diatur".to_string()),
                ref other => other
                    .preset_template()
                    .map(|u| format!("DoH: {u}"))
                    .unwrap_or_else(|| "DNS: Sistem".to_string()),
            };
            let px_endpoint = match prof.proxy_mode {
                ProxyMode::Direct => "Proxy: Direct (Tanpa proxy)".to_string(),
                ProxyMode::Http => format!(
                    "Proxy: http://{}",
                    prof.proxy_address.as_deref().unwrap_or("-")
                ),
                ProxyMode::Socks5 => format!(
                    "Proxy: socks5://{}",
                    prof.proxy_address.as_deref().unwrap_or("-")
                ),
            };
            let pending = data.pending_dns_profiles.contains(&prof.id)
                || data.pending_proxy_profiles.contains(&prof.id);
            let hint = if data.is_ephemeral {
                "Tab Ephemeral mengikuti jaringan sistem (Direct)"
            } else if pending {
                "Tersimpan | Aktif di tab baru atau refresh manual"
            } else {
                "Perubahan berlaku di tab baru atau refresh manual"
            };
            draw_text(
                rt,
                &f.ui_11,
                &endpoint,
                LogicalRect::new(info_card.x + 12.0, info_card.y + 10.0, card_w - 24.0, 18.0),
                pal.text_muted,
                TextAlign::Left,
            );
            draw_text(
                rt,
                &f.ui_11,
                &px_endpoint,
                LogicalRect::new(info_card.x + 12.0, info_card.y + 32.0, card_w - 24.0, 18.0),
                pal.text_muted,
                TextAlign::Left,
            );
            draw_text(
                rt,
                &f.ui_11,
                hint,
                LogicalRect::new(info_card.x + 12.0, info_card.y + 56.0, card_w - 24.0, 18.0),
                if pending { pal.accent } else { pal.text_muted },
                TextAlign::Left,
            );
        }
        unscroll_h += info_card.h;
    } else {
        let empty_card = LogicalRect::new(x, y, card_w, 64.0);
        if empty_card.y + empty_card.h >= scroll_top && empty_card.y <= clip_bottom {
            fill_rounded(rt, empty_card, 8.0, pal.surface_bg);
            draw_rounded(rt, empty_card, 8.0, 1.0, pal.border);
            draw_text(
                rt,
                &f.ui_11,
                "Belum ada profil persisten untuk diatur.",
                LogicalRect::new(empty_card.x + 12.0, empty_card.y + 20.0, card_w - 24.0, 20.0),
                pal.text_muted,
                TextAlign::Left,
            );
        }
        unscroll_h += empty_card.h;
    }
    unscroll_h
}
