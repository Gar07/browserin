use super::*;

pub(super) fn get_edit_text(ed: HWND) -> String {
    let mut buf = [0_u16; 8192];
    let len = unsafe { GetWindowTextW(ed, &mut buf) } as usize;
    String::from_utf16_lossy(&buf[..len])
}

impl DrawerInner {
    pub(super) fn layout_edit(&self) {
        let tab = self.snapshot.borrow().as_ref().map(|s| s.active);
        let mut rc = RECT::default();
        unsafe {
            let _ = GetClientRect(self.hwnd, &mut rc);
        }
        let dpi = unsafe { GetDpiForWindow(self.hwnd) }.max(96);
        let w_dip = px_to_dip((rc.right - rc.left).max(1), dpi);
        let card_w = (w_dip - 28.0).max(120.0);
        let sub_y = 44.0 + 15.0;
        unsafe {
            match tab {
                Some(DrawerTab::Bookmarks)
                | Some(DrawerTab::History)
                | Some(DrawerTab::Profiles)
                | Some(DrawerTab::Downloads)
                | Some(DrawerTab::DeveloperToolbox) => {
                    let _ = ShowWindow(self.prompt_hwnd, SW_HIDE);
                    let _ = SetWindowPos(
                        self.edit_hwnd,
                        None,
                        dip_to_px(40.0, dpi),
                        dip_to_px(sub_y, dpi),
                        dip_to_px((card_w - 64.0).max(60.0), dpi),
                        dip_to_px(20.0, dpi),
                        SWP_NOZORDER | SWP_NOACTIVATE | SWP_SHOWWINDOW,
                    );
                }
                Some(DrawerTab::AiAssistant) => {
                    // Multi-line prompt box below the Chat/Image subtab
                    // strip (header 44 + strip 36 + box top padding 9 +
                    // inset 7), sized to the backdrop in drawer.rs.
                    let _ = ShowWindow(self.edit_hwnd, SW_HIDE);
                    let _ = SetWindowPos(
                        self.prompt_hwnd,
                        None,
                        dip_to_px(20.0, dpi),
                        dip_to_px(96.0, dpi),
                        dip_to_px((card_w - 12.0).max(60.0), dpi),
                        dip_to_px((AI_PROMPT_BOX_H - 14.0).max(20.0), dpi),
                        SWP_NOZORDER | SWP_NOACTIVATE | SWP_SHOWWINDOW,
                    );
                }
                Some(DrawerTab::Workspaces) => {
                    let _ = ShowWindow(self.prompt_hwnd, SW_HIDE);
                    let _ = SetWindowPos(
                        self.edit_hwnd,
                        None,
                        dip_to_px(20.0, dpi),
                        dip_to_px(sub_y, dpi),
                        dip_to_px((card_w - 114.0).max(60.0), dpi),
                        dip_to_px(20.0, dpi),
                        SWP_NOZORDER | SWP_NOACTIVATE | SWP_SHOWWINDOW,
                    );
                }
                _ => {
                    let _ = ShowWindow(self.edit_hwnd, SW_HIDE);
                    let _ = ShowWindow(self.prompt_hwnd, SW_HIDE);
                }
            }
        }
    }
}
