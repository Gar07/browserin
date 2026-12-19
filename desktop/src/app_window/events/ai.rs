//! AI controller state events.
//!
//! Child of `app_window::events`: reaches shell state/helpers via
//! `super::super::*`. Behavior is unchanged by the move.

use super::*;

impl BrowserWindow {
    pub(super) fn ev_ai(&mut self, ev: AppEvent) {
        match ev {
            AppEvent::AiTextState { status, output, ready, plugin, href, public_id, webdriver } => {
                self.handle_ai_text_state(&status, &output, ready, plugin, &href, &public_id, webdriver);
            }
            AppEvent::AiImageState { status, ready, plugin, images, href, public_id, webdriver, note } => {
                self.handle_ai_image_state(&status, ready, plugin, &images, &href, &public_id, webdriver, &note);
            }
            AppEvent::AiImageDone { status, images } => {
                self.handle_ai_image_done(&status, &images);
            }
            AppEvent::PasswordCaptured {
                tab_id,
                origin,
                username,
                password,
            } => {
                if self.core.lock.is_locked() {
                    return;
                }
                let save_enabled = self.core.preferences.lock().unwrap_or_else(|e| e.into_inner()).save_passwords;
                let Some(tab) = self.tabs.iter().find(|t| t.entry.id == tab_id) else {
                    return;
                };
                let pid = tab.entry.profile_id.clone();
                let pname = tab.entry.profile_key.clone();
                let pcol = tab.entry.profile_color.clone();
                let Some(norm_origin) = should_prompt_password_save(
                    &self.core.passwords,
                    save_enabled,
                    tab.entry.is_ephemeral,
                    &pid,
                    &origin,
                    &username,
                    &password,
                ) else {
                    return;
                };

                let mut rc = RECT::default();
                unsafe {
                    let _ = GetClientRect(self.hwnd, &mut rc);
                }
                let dpi = unsafe { GetDpiForWindow(self.hwnd) }.max(96);
                let w_dip = px_to_dip((rc.right - rc.left).max(1), dpi);
                let density = self.core.preferences.lock().unwrap_or_else(|e| e.into_inner()).ui_density;
                let (tab_h, bar_h) = shell_metrics(density);
                let top_h = tab_h + bar_h + if self.find_open { 38.0 } else { 0.0 };
                let mut pt = POINT {
                    x: dip_to_px((w_dip - 356.0).max(8.0), dpi),
                    y: dip_to_px(top_h + 6.0, dpi),
                };
                unsafe {
                    let _ = ClientToScreen(self.hwnd, &mut pt);
                }
                self.menu_ctx = Some(MenuContext::PasswordPrompt(PendingPasswordSave {
                    profile_id: pid,
                    origin: norm_origin.clone(),
                    username: username.clone(),
                    password,
                }));
                self.popup.show_save_password(
                    pt.x,
                    pt.y,
                    pname,
                    pcol,
                    norm_origin,
                    username,
                );
            }
            _ => {}
        }
    }
}
