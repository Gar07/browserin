use super::*;
use super::modal::*;

pub(crate) struct ProfileFormResult {
    pub name: String,
    pub color: String,
    pub default_url: String,
}

pub(crate) fn estimate_confirm_modal_size(msg: &str) -> (f32, f32) {
    if !msg.contains('\n') && msg.chars().count() < 110 {
        return (420.0, 152.0);
    }
    let lines: f32 = msg
        .split('\n')
        .map(|para| {
            if para.trim().is_empty() {
                0.7
            } else {
                (para.chars().count() as f32 / 48.0).ceil()
            }
        })
        .sum();
    let h = (104.0 + lines * 18.0).clamp(180.0, 420.0);
    (450.0, h)
}

#[derive(Clone, Copy, Debug)]
pub(super) struct ConfirmMessageLayout {
    pub(super) icon_box: LogicalRect,
    pub(super) text_box: LogicalRect,
}

pub(super) fn compute_confirm_message_layout(w_dip: f32, h_dip: f32, text_h: f32) -> ConfirmMessageLayout {
    let icon_box = LogicalRect::new(20.0, 20.0, 32.0, 32.0);
    let msg_x = icon_box.x + icon_box.w + 14.0;
    let footer_y = h_dip - 60.0;
    let msg_y = if text_h > 0.0 && text_h <= 22.0 {
        icon_box.y + ((icon_box.h - text_h) * 0.5 - 1.0).max(0.0)
    } else {
        icon_box.y + 6.0
    };
    let text_box = LogicalRect::new(
        msg_x,
        msg_y,
        (w_dip - msg_x - 20.0).max(80.0),
        (footer_y - msg_y - 12.0).max(24.0),
    );
    ConfirmMessageLayout { icon_box, text_box }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TorrentConfirmChoice {
    StartTorrent,
    SaveTorrentFile,
    Cancel,
}

pub(super) fn confirm_modal_button_rects(
    w_dip: f32,
    h_dip: f32,
    has_secondary: bool,
) -> (LogicalRect, Option<LogicalRect>, LogicalRect) {
    let y = h_dip - 46.0;
    let gap = 8.0;
    let right = w_dip - 18.0;
    if has_secondary {
        let ok_w = 104.0;
        let sec_w = 124.0;
        let cancel_w = 76.0;
        let ok_r = LogicalRect::new(right - ok_w, y, ok_w, 32.0);
        let sec_r = LogicalRect::new(ok_r.x - gap - sec_w, y, sec_w, 32.0);
        let cancel_r = LogicalRect::new(sec_r.x - gap - cancel_w, y, cancel_w, 32.0);
        (cancel_r, Some(sec_r), ok_r)
    } else {
        let ok_w = 96.0;
        let cancel_w = 82.0;
        let ok_r = LogicalRect::new(right - ok_w, y, ok_w, 32.0);
        let cancel_r = LogicalRect::new(ok_r.x - gap - cancel_w, y, cancel_w, 32.0);
        (cancel_r, None, ok_r)
    }
}

pub(crate) fn show_confirm_modal(
    owner: HWND,
    factories: Rc<D2dFactorySet>,
    palette: ThemePalette,
    title: &str,
    message: &str,
    confirm_label: &str,
) -> bool {
    show_confirm_modal_impl(owner, factories, palette, title, message, confirm_label, false)
}

pub(crate) fn show_warning_confirm_modal(
    owner: HWND,
    factories: Rc<D2dFactorySet>,
    palette: ThemePalette,
    title: &str,
    message: &str,
    confirm_label: &str,
) -> bool {
    show_confirm_modal_impl(owner, factories, palette, title, message, confirm_label, true)
}

pub(crate) fn show_torrent_confirm_modal(
    owner: HWND,
    factories: Rc<D2dFactorySet>,
    palette: ThemePalette,
    message: &str,
    is_warning: bool,
    allow_save_file: bool,
) -> TorrentConfirmChoice {
    let outcome = run_modal_inner(
        owner,
        factories,
        palette,
        ModalSpec {
            title: "Konfirmasi Unduh Torrent".into(),
            message: Some(message.into()),
            is_warning,
            confirm_label: "Mulai Unduh".into(),
            secondary_label: allow_save_file.then(|| "Simpan .torrent".to_string()),
            show_name_input: false,
            single_input: false,
            mask_inputs: false,
            single_hint: None,
            allow_torrent_file: false,
            allow_empty_confirm: false,
            first_label: String::new(),
            second_label: String::new(),
            empty_error: String::new(),
            initial_name: String::new(),
            initial_default_url: String::new(),
            presets: vec![],
            selected_color: String::new(),
            error_msg: None,
        },
    );
    if outcome.secondary {
        TorrentConfirmChoice::SaveTorrentFile
    } else if outcome.form.is_some() {
        TorrentConfirmChoice::StartTorrent
    } else {
        TorrentConfirmChoice::Cancel
    }
}

pub(super) fn show_confirm_modal_impl(
    owner: HWND,
    factories: Rc<D2dFactorySet>,
    palette: ThemePalette,
    title: &str,
    message: &str,
    confirm_label: &str,
    is_warning: bool,
) -> bool {
    run_modal(
        owner,
        factories,
        palette,
        ModalSpec {
            title: title.into(),
            message: Some(message.into()),
            is_warning,
            confirm_label: confirm_label.into(),
            secondary_label: None,
            show_name_input: false,
            single_input: false,
            mask_inputs: false,
            single_hint: None,
            allow_torrent_file: false,
            allow_empty_confirm: false,
            first_label: String::new(),
            second_label: String::new(),
            empty_error: String::new(),
            initial_name: String::new(),
            initial_default_url: String::new(),
            presets: vec![],
            selected_color: String::new(),
            error_msg: None,
        },
    )
    .is_some()
}

