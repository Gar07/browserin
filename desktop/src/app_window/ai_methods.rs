use super::*;

impl BrowserWindow {
    pub(super) fn ai_profile_pair(&self) -> (String, bool) {
        if let Some(t) = self.active_tab() {
            return (t.entry.profile_id.clone(), t.entry.is_ephemeral);
        }
        let def = self
            .core
            .preferences
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .default_profile
            .clone();
        match def {
            Some(d) => (d, false),
            None => ("ephemeral".to_string(), true),
        }
    }

    /// Environment details for hidden AI controllers, derived from
    /// the active tab's profile (ephemeral stays ephemeral).
    pub(super) fn ai_env_pair(&self) -> (String, String, String, bool, String, Option<String>) {
        let (pid, eph) = self.ai_profile_pair();
        if eph {
            return (
                pid,
                "Ephemeral".to_string(),
                EPHEMERAL_BADGE_COLOR.to_string(),
                true,
                self.core.ephemeral_dir.join("ai-hidden").display().to_string(),
                None,
            );
        }
        if let Some(rec) = find_profile_record(
            &self.core.profiles_dir,
            &self.core.profiles_store_path,
            &self.core.profile_names_path,
            &pid,
        ) {
            let dir = profile_data_dir(&self.core.profiles_dir, &rec.id);
            let proxy = build_profile_proxy_url(&rec.proxy_mode, rec.proxy_address.as_deref())
                .ok()
                .flatten()
                .map(|u| u.to_string());
            return (
                rec.id,
                rec.name,
                rec.color,
                false,
                dir.display().to_string(),
                proxy,
            );
        }
        (
            "ephemeral-ai".to_string(),
            "Ephemeral".to_string(),
            EPHEMERAL_BADGE_COLOR.to_string(),
            true,
            self.core.ephemeral_dir.join("ai-hidden").display().to_string(),
            None,
        )
    }

    /// Ensures the hidden headless controller for `image` exists in
    /// the current profile environment. Returns true when a live
    /// controller is already mapped (caller may navigate it now);
    /// false when creation is in flight (WebViewCreated will fire).
    pub(super) fn ensure_ai_controller(&mut self, image: bool) -> bool {
        let id = if image { AI_IMAGE_CTRL_ID } else { AI_TEXT_CTRL_ID };
        let (pid, pname, pcolor, eph, data_dir, proxy) = self.ai_env_pair();
        let key = format!("{data_dir}|{}", proxy.as_deref().unwrap_or(""));
        if let Some(ctrl) = self.controllers.borrow().get(id).cloned() {
            if self.ai_env_key.as_deref() == Some(key.as_str()) {
                return true;
            }
            ctrl.close();
            self.controllers.borrow_mut().remove(id);
            self.ai_env_key = None;
            // The pending chat prompt is intentionally kept: if a
            // request was in flight, the recreated controller will
            // navigate to the generator and the shell poll will
            // (re)send once its plugin is ready (sent flags reset).
            self.ai_text_sent = false;
            self.ai_image_sent = false;
            self.ai_image_visible = false;
        }
        self.ai_env_key = Some(key);
        let core_ref = self.core.clone();
        let provider: Rc<dyn Fn() -> Vec<(String, String, bool)>> = Rc::new(move || {
            let def = core_ref
                .preferences
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .default_profile
                .clone();
            sync_profiles_store(
                &core_ref.profiles_dir,
                &core_ref.profiles_store_path,
                &core_ref.profile_names_path,
                def.as_deref(),
            )
            .into_iter()
            .map(|p| (p.id, p.name, false))
            .collect()
        });
        create_tab_webview(
            self.hwnd,
            self.tx.clone(),
            self.env_cache.clone(),
            self.controllers.clone(),
            provider,
            TabSpawnParams {
                tab_id: id.to_string(),
                profile_id: pid,
                profile_name: pname,
                profile_color: pcolor,
                is_ephemeral: eph,
                data_dir,
                proxy_url: proxy,
                initial_url: "about:blank".to_string(),
                download_prefs_provider: self.make_download_prefs_provider(),
                bounds: RECT { left: 0, top: 0, right: 1, bottom: 1 },
                // Deliberately visible at 1x1: a WebView2 controller
                // with IsVisible=false reports a hidden document, so
                // Chromium throttles its timers (the generator's
                // plugin-wait and our result pollers) to ~1/min,
                // which made chat/image requests appear dead. Idle
                // 1x1 is effectively invisible to the user; for
                // image generation the surface is temporarily
                // enlarged (`set_ai_image_visible`) because the
                // cross-origin embed + its Turnstile widget still
                // stall in an occluded 1x1 document.
                visible: true,
                zoom_factor: 1.0,
                bg_color: palette_bg_rgb(&self.palette),
                mobile_emulation: None,
                mobile_sim: None,
                install_dev_hooks: false,
                core: self.core.clone(),
            },
        );
        false
    }

    /// Queues a chat prompt for the hidden text controller. The
    /// shell poller (Win32 timer + ExecuteScript results) watches
    /// the generator page and sends the prompt via its public
    /// `browserinText.sendPrompt` API once its AI plugin is ready;
    /// streaming replies come back through the same poll.
    pub(super) fn ai_send_chat(&mut self, prompt: &str) {
        if self.ai_chat_busy {
            eprintln!("AI chat: send ignored while busy");
            return;
        }
        self.ai_chat.push(AiChatEntry {
            user: true,
            text: prompt.to_string(),
        });
        self.ai_chat.push(AiChatEntry {
            user: false,
            text: String::new(),
        });
        self.ai_chat_busy = true;
        self.ai_chat_status = "Memuat AI...".to_string();
        self.ai_text_sent = false;
        self.ai_text_redirected = false;
        let live = self.ensure_ai_controller(false);
        self.ai_pending_text_prompt = Some(prompt.to_string());
        if live {
            if let Some(ctrl) = self.controllers.borrow().get(AI_TEXT_CTRL_ID).cloned() {
                ctrl.enable_focus_emulation(); ctrl.install_document_script(AI_WEBDRIVER_SPOOF_JS);
                ctrl.navigate(AI_TEXT_HIDDEN_URL);
            } else {
                eprintln!("AI chat: controller vanished before navigate");
            }
        }
        self.arm_ai_watchdog();
        self.arm_ai_poll();
        if self.drawer.is_some() {
            self.sync_drawer(false);
        }
    }

    /// Queues an image prompt for the hidden image controller. The
    /// shell poller waits for the generator's `imgGen` plugin and
    /// then starts generation via `imgGen.generate({prompt, count})`;
    /// finished data URLs are read back by the same poll.
    pub(super) fn ai_send_image(&mut self, prompt: &str) {
        if self.ai_image_busy {
            eprintln!("AI image: send ignored while busy");
            return;
        }
        self.ai_last_image_prompt = prompt.to_string();
        self.ai_images.push(AiImageEntry {
            prompt: prompt.to_string(),
            status: "Memuat AI...".to_string(),
            file_path: None,
        });
        self.ai_image_busy = true;
        self.ai_image_status = "Memuat AI...".to_string();
        self.ai_image_sent = false;
        self.ai_image_redirected = false;
        if self.ensure_ai_controller(true) {
            if let Some(ctrl) = self.controllers.borrow().get(AI_IMAGE_CTRL_ID).cloned() {
                ctrl.enable_focus_emulation(); ctrl.install_document_script(AI_WEBDRIVER_SPOOF_JS);
                ctrl.navigate(AI_IMAGE_HIDDEN_URL);
            } else {
                eprintln!("AI image: controller vanished before navigate");
            }
        }
        self.arm_ai_watchdog();
        self.arm_ai_poll();
        if self.drawer.is_some() {
            self.sync_drawer(false);
        }
    }

    /// Arms the AI watchdog: if neither chat nor image produces a
    /// terminal status within 180 s, the sidebar shows a visible
    /// timeout error instead of hanging on "Memuat AI..." forever.
    pub(super) fn arm_ai_watchdog(&mut self) {
        unsafe {
            let _ = SetTimer(Some(self.hwnd), TIMER_AI_WATCHDOG, 180_000, None);
        }
    }

    pub(super) fn disarm_ai_watchdog(&mut self) {
        unsafe {
            let _ = KillTimer(Some(self.hwnd), TIMER_AI_WATCHDOG);
        }
    }

    pub(super) fn ai_watchdog_tick(&mut self) {
        let mut changed = false;
        if self.ai_chat_busy {
            self.ai_chat_busy = false;
            self.ai_chat_status =
                "Gagal: AI tidak merespons (timeout 180 dtk). Coba lagi atau periksa koneksi.".to_string();
            if let Some(last) = self.ai_chat.iter_mut().rev().find(|e| !e.user) {
                if last.text.is_empty() {
                    last.text = self.ai_chat_status.clone();
                }
            }
            changed = true;
        }
        if self.ai_image_busy {
            self.ai_image_busy = false;
            self.ai_image_status =
                "Gagal: AI tidak merespons (timeout 180 dtk). Coba lagi atau periksa koneksi.".to_string();
            if let Some(last) = self.ai_images.last_mut() {
                if last.file_path.is_none() {
                    last.status = self.ai_image_status.clone();
                }
            }
            self.set_ai_image_visible(false);
            changed = true;
        }
        self.stop_ai_poll_if_idle();
        if changed && self.drawer.is_some() {
            self.sync_drawer(false);
        }
    }

    /// Arms the shell-side AI poll (700 ms): each tick executes a
    /// small status script in the busy hidden controller(s) and the
    /// JSON result returns as an `AiTextState`/`AiImageState` event.
    pub(super) fn arm_ai_poll(&mut self) {
        unsafe {
            let _ = SetTimer(Some(self.hwnd), TIMER_AI_POLL, 700, None);
        }
    }

    pub(super) fn stop_ai_poll_if_idle(&mut self) {
        if !self.ai_chat_busy && !self.ai_image_busy {
            unsafe {
                let _ = KillTimer(Some(self.hwnd), TIMER_AI_POLL);
            }
        }
    }

    pub(super) fn ai_poll_tick(&mut self) {
        if self.ai_chat_busy {
            if let Some(ctrl) = self.controllers.borrow().get(AI_TEXT_CTRL_ID).cloned() {
                ctrl.execute_script_with_result(AI_TEXT_POLL_JS, self.hwnd, self.tx.clone());
            }
        }
        if self.ai_image_busy && self.ai_image_visible {
            self.set_ai_image_visible(true);
        }
        if self.ai_image_busy {
            if let Some(ctrl) = self.controllers.borrow().get(AI_IMAGE_CTRL_ID).cloned() {
                ctrl.execute_script_with_result(AI_IMAGE_POLL_JS, self.hwnd, self.tx.clone());
            }
        }
        self.stop_ai_poll_if_idle();
    }

    pub(super) fn ai_stop_current(&mut self) {
        let (id, script): (&str, &str) = match self.ai_subtab {
            AiSubTab::Chat => (
                AI_TEXT_CTRL_ID,
                "if(window.browserinText){window.browserinText.stop();}",
            ),
            AiSubTab::Image => (
                AI_IMAGE_CTRL_ID,
                "if(window.imgGen){window.imgGen.stop();}",
            ),
        };
        if let Some(ctrl) = self.controllers.borrow().get(id).cloned() {
            ctrl.execute_script(script);
        }
        if matches!(self.ai_subtab, AiSubTab::Image) {
            self.set_ai_image_visible(false);
        }
    }

    /// Shows or hides the image controller's real surface.
    ///
    /// Image generation cannot complete in a 1x1 occluded
    /// controller: the Perchance embed (cross-origin subframe)
    /// starts hidden, and its Cloudflare Turnstile verification
    /// widget never finishes there, so generation stalls at
    /// "generating" forever (CDP focus emulation does not reach
    /// cross-origin subframes). While a generation runs, the
    /// controller therefore gets a genuinely visible rect at
    /// the viewport's bottom-left; every terminal path restores
    /// the 1x1 bounds. The bottom-left corner overlaps the web
    /// page briefly — that visibility is exactly what the embed
    /// needs. Re-asserted on every shell poll tick while busy
    /// so window resizes cannot strand it offscreen.
    pub(super) fn set_ai_image_visible(&mut self, show: bool) {
        self.ai_image_visible = show;
        let rect = if show {
            let dpi = unsafe { GetDpiForWindow(self.hwnd) }.max(96);
            ai_image_visible_rect_px(self.viewport_px_rect(), dpi)
        } else {
            RECT { left: 0, top: 0, right: 1, bottom: 1 }
        };
        if let Some(ctrl) = self.controllers.borrow().get(AI_IMAGE_CTRL_ID).cloned() {
            ctrl.set_bounds(rect, true);
        }
    }

    /// Asks the active page (via a shell-injected script) to post its
    /// selection/text back so it can be sent to the AI generator.
    /// Only ever triggered by an explicit drawer click.
}
