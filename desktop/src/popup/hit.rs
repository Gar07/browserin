use super::*;

impl PopupInner {
    pub(super) fn hit_at(&self, px: f32, py: f32) -> Option<usize> {
        let mut y = PAD;
        match &*self.content.borrow() {
            PopupContent::Suggestions { items, .. } => {
                for (idx, _) in items.iter().enumerate() {
                    if py >= y && py < y + ROW_H {
                        return Some(idx);
                    }
                    y += ROW_H;
                }
            }
            PopupContent::Menu { rows } => {
                for (idx, row) in rows.iter().enumerate() {
                    let h = if row.is_separator { 9.0 } else { 32.0 };
                    if !row.is_separator && py >= y && py < y + h {
                        return Some(idx);
                    }
                    y += h;
                }
            }
            PopupContent::SavePassword { .. } => {
                for idx in 0..3 {
                    if save_pw_btn_rect(idx).contains(px, py) {
                        return Some(idx);
                    }
                }
            }
            PopupContent::Tooltip { .. } | PopupContent::WarningTooltip { .. } => {}
            PopupContent::AdblockQuick {
                host,
                is_local_bypass,
                blocked_popups,
                ..
            } => {
                let can_site = !*is_local_bypass && !host.is_empty();
                for idx in 0..3 {
                    let r = adblock_btn_rect(idx, can_site);
                    if r.w > 0.0 && r.contains(px, py) {
                        return Some(idx);
                    }
                }
                for row_idx in 0..blocked_popups.len().min(2) {
                    if adblock_open_popup_btn_rect(row_idx).contains(px, py) {
                        return Some(3 + row_idx);
                    }
                }
            }
        }
        None
    }
}
