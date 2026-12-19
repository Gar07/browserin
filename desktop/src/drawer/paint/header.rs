use super::*;
use super::super::*;
use super::super::filter::*;
use super::super::widgets::*;
use super::super::widgets2::*;

#[allow(clippy::too_many_arguments)]
pub(super) fn paint_header(
    rt: &ID2D1HwndRenderTarget,
    f: &D2dFactorySet,
    pal: ThemePalette,
    area: LogicalRect,
    hover: Option<(f32, f32)>,
    data: &DrawerSnapshot,
    x: f32,
    card_w: f32,
    mut scroll_top: f32,
    hits: &mut Vec<DrawerHit>,
) -> f32 {
// Pinned top sub-bar for search/create controls (stays anchored while scrolling below)
match data.active {
    DrawerTab::Bookmarks => {
        draw_search_box(
            rt,
            f,
            pal,
            x,
            scroll_top + 9.0,
            card_w,
            &data.bookmark_query,
            DrawerAction::BookmarkClearQuery,
            hover,
            &mut hits,
        );
        scroll_top += 50.0;
        draw_line(rt, area.x + 1.0, scroll_top, area.x + area.w, scroll_top, 1.0, pal.border);

        let sub_h = 36.0_f32;
        let rects = compute_subtab_rects(area.x, area.w, scroll_top, sub_h, [1.0_f32, 1.0]);
        draw_subtab_strip(
            rt,
            f,
            pal,
            area.x,
            area.w,
            scroll_top,
            sub_h,
            hover,
            rects,
            [
                (
                    BookmarkScopeFilter::ActiveProfile,
                    "Profil Aktif",
                    DrawerAction::BookmarkFilterSelect as fn(BookmarkScopeFilter) -> DrawerAction,
                ),
                (
                    BookmarkScopeFilter::All,
                    "Semua",
                    DrawerAction::BookmarkFilterSelect,
                ),
            ],
            data.bookmark_filter,
            &mut hits,
        );
        scroll_top += sub_h;
    }
    DrawerTab::History => {
        draw_search_box(
            rt,
            f,
            pal,
            x,
            scroll_top + 9.0,
            card_w,
            &data.history_query,
            DrawerAction::HistoryClearQuery,
            hover,
            &mut hits,
        );
        scroll_top += 50.0;
        draw_line(rt, area.x + 1.0, scroll_top, area.x + area.w, scroll_top, 1.0, pal.border);
    }
    DrawerTab::Profiles => {
        draw_search_box(
            rt,
            f,
            pal,
            x,
            scroll_top + 9.0,
            card_w,
            &data.profile_query,
            DrawerAction::ProfileClearQuery,
            hover,
            &mut hits,
        );
        scroll_top += 50.0;
        draw_line(rt, area.x + 1.0, scroll_top, area.x + area.w, scroll_top, 1.0, pal.border);
    }
    DrawerTab::Workspaces => {
        let sub_y = scroll_top + 9.0;
        let save_w = 88.0_f32;
        let name_box = LogicalRect::new(x, sub_y, (card_w - save_w - 8.0).max(80.0), 32.0);
        fill_rounded(rt, name_box, 8.0, pal.omnibox_bg);
        draw_rounded(rt, name_box, 8.0, 1.0, pal.border);
        let save_r = LogicalRect::new(x + card_w - save_w, sub_y, save_w, 32.0);
        draw_btn(rt, f, pal, save_r, "Simpan", true, false, hover);
        hits.push(DrawerHit {
            rect: save_r,
            action: DrawerAction::WorkspaceCreate,
        });
        scroll_top += 50.0;
        draw_line(rt, area.x + 1.0, scroll_top, area.x + area.w, scroll_top, 1.0, pal.border);
    }
    DrawerTab::Downloads => {
        draw_search_box(
            rt,
            f,
            pal,
            x,
            scroll_top + 9.0,
            card_w,
            &data.download_query,
            DrawerAction::DownloadClearQuery,
            hover,
            &mut hits,
        );
        scroll_top += 50.0;
        draw_line(rt, area.x + 1.0, scroll_top, area.x + area.w, scroll_top, 1.0, pal.border);

        let sub_h = 36.0_f32;
        let rects = compute_subtab_rects(area.x, area.w, scroll_top, sub_h, [1.0_f32, 1.0, 1.0]);
        draw_subtab_strip(
            rt,
            f,
            pal,
            area.x,
            area.w,
            scroll_top,
            sub_h,
            hover,
            rects,
            [
                (DownloadFilter::All, "Semua", DrawerAction::DownloadFilterSelect as fn(DownloadFilter) -> DrawerAction),
                (DownloadFilter::Active, "Aktif", DrawerAction::DownloadFilterSelect),
                (DownloadFilter::Completed, "Selesai", DrawerAction::DownloadFilterSelect),
            ],
            data.download_filter,
            &mut hits,
        );
        scroll_top += sub_h;
    }
    DrawerTab::AiAssistant => {
        let sub_h = 36.0_f32;
        let rects = compute_subtab_rects(area.x, area.w, scroll_top, sub_h, [1.0_f32, 1.0]);
        draw_subtab_strip(
            rt,
            f,
            pal,
            area.x,
            area.w,
            scroll_top,
            sub_h,
            hover,
            rects,
            [
                (AiSubTab::Chat, "Chat", DrawerAction::SelectAiTab as fn(AiSubTab) -> DrawerAction),
                (AiSubTab::Image, "Image Generator", DrawerAction::SelectAiTab),
            ],
            data.ai_subtab,
            &mut hits,
        );
        scroll_top += sub_h;
        // Prompt box backdrop (the actual EDIT child is positioned
        // by drawer_win::layout_edit below the strip). Multi-line,
        // sized for about five rows of prompt text.
        let prompt_box = LogicalRect::new(x, scroll_top + 9.0, card_w, AI_PROMPT_BOX_H);
        if prompt_box.y + prompt_box.h >= area.y && prompt_box.y <= area.y + area.h {
            fill_rounded(rt, prompt_box, 8.0, pal.surface_bg);
            draw_rounded(rt, prompt_box, 8.0, 1.0, pal.border);
        }
        // Send / Stop row directly under the prompt box, in the
        // fixed header above the scrolling transcript/results.
        let btn_y = scroll_top + 9.0 + AI_PROMPT_BOX_H + 8.0;
        let half_w = ((card_w - 8.0) * 0.5).max(80.0);
        let send_r = LogicalRect::new(x, btn_y, half_w, 32.0);
        let stop_r = LogicalRect::new(x + half_w + 8.0, btn_y, (card_w - half_w - 8.0).max(80.0), 32.0);
        draw_btn(rt, f, pal, send_r, "Kirim", true, false, hover);
        draw_btn(rt, f, pal, stop_r, "Berhenti", false, true, hover);
        hits.push(DrawerHit { rect: send_r, action: DrawerAction::AiSendCurrent });
        hits.push(DrawerHit { rect: stop_r, action: DrawerAction::AiStopCurrent });
        scroll_top += 9.0 + AI_PROMPT_BOX_H + 48.0;
        draw_line(rt, area.x + 1.0, scroll_top, area.x + area.w, scroll_top, 1.0, pal.border);
    }
    DrawerTab::Monitor => {
        let sub_h = 36.0_f32;
        let rects = compute_monitor_tab_rects(area.x, area.w, scroll_top, sub_h);
        draw_subtab_strip(
            rt,
            f,
            pal,
            area.x,
            area.w,
            scroll_top,
            sub_h,
            hover,
            rects,
            [
                (MonitorSubTab::Info, "Info", DrawerAction::SelectMonitorTab as fn(MonitorSubTab) -> DrawerAction),
                (MonitorSubTab::Settings, "Pengaturan", DrawerAction::SelectMonitorTab),
                (MonitorSubTab::Dns, "Jaringan", DrawerAction::SelectMonitorTab),
                (MonitorSubTab::Passwords, "Kata Sandi", DrawerAction::SelectMonitorTab),
            ],
            data.monitor_subtab,
            &mut hits,
        );
        scroll_top += sub_h;
    }
    DrawerTab::DeveloperToolbox => {
        draw_search_box(
            rt,
            f,
            pal,
            x,
            scroll_top + 9.0,
            card_w,
            &data.dev_query,
            DrawerAction::DevClearQuery,
            hover,
            &mut hits,
        );
        scroll_top += 50.0;
        draw_line(rt, area.x + 1.0, scroll_top, area.x + area.w, scroll_top, 1.0, pal.border);
    }
}

    scroll_top
}
