use super::*;

impl BrowserWindow {
    pub(super) fn request_ai_page_context(&mut self, mode: AiContextMode) {
        let Some(t) = self.active_tab().cloned() else {
            self.action_notice = Some("Buka halaman web terlebih dahulu.".into());
            self.sync_drawer(false);
            return;
        };
        if is_ai_url(&t.entry.url)
            || local_media_tab_kind(&t.entry.url).is_some()
            || is_blank_url(&t.entry.url)
        {
            self.action_notice =
                Some("Buka halaman web biasa dulu, lalu coba lagi.".into());
            self.sync_drawer(false);
            return;
        }
        let script = "(function(){try{var sel=(window.getSelection?window.getSelection().toString():'');var hasSel=sel.trim().length>0;var txt=hasSel?sel:(document.body?document.body.innerText:'');if(window.chrome&&window.chrome.webview){window.chrome.webview.postMessage({kind:'roletab_ai_page_text',title:document.title||'',url:location.href,text:txt.slice(0,30000),has_selection:hasSel});}}catch(e){}})();";
        self.pending_ai_context = Some(PendingAiContext {
            source_tab_id: t.entry.id.clone(),
            mode,
        });
        if let Some(ctrl) = self.controllers.borrow().get(&t.entry.id).cloned() {
            ctrl.execute_script(script);
            self.action_notice = Some("Mengambil teks halaman untuk AI...".into());
        } else {
            self.pending_ai_context = None;
            self.action_notice = Some("WebView halaman belum siap.".into());
            eprintln!("AI: controller for source tab {} not found", t.entry.id);
        }
        self.sync_drawer(false);
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn handle_ai_text_state(&mut self, status: &str, output: &str, ready: bool, plugin: bool, href: &str, public_id: &str, webdriver: bool) {
        let terminal = matches!(status, "done" | "error" | "stopped");
        if terminal {
            self.disarm_ai_watchdog();
        }
        match status {
            "loading" => {
                self.ai_chat_busy = true;
                self.ai_chat_status = "AI sedang menulis...".to_string();
            }
            "done" => {
                self.ai_chat_busy = false;
                self.ai_chat_status = "Selesai".to_string();
            }
            "error" => {
                self.ai_chat_busy = false;
                self.ai_chat_status = "Gagal — lihat pesan terakhir".to_string();
            }
            "stopped" => {
                self.ai_chat_busy = false;
                self.ai_chat_status = "Dihentikan".to_string();
            }
            _ => {
                if self.ai_chat_busy {
                    self.ai_chat_status = if !ready {
                        let host = ai_host_label(href);
                        if host.is_empty() || host == "about:blank" {
                            "Memuat generator AI...".to_string()
                        } else {
                            format!("Memuat generator AI… ({host}, wd={})", if webdriver { "on" } else { "off" })
                        }
                    } else if !plugin {
                        "Menunggu plugin AI generator...".to_string()
                    } else if self.ai_text_sent {
                        "AI sedang menulis...".to_string()
                    } else {
                        "Mengirim ke AI...".to_string()
                    };
                }
            }
        }
        // One retry: if the poll shows we are not on the canonical
        // generator host top frame (the shell redirected us to the
        // perchance.org parent page, or we are sitting on the null
        // redirector stub), re-register the webdriver spoof and
        // navigate to the canonical host once — with the
        // poll-reported publicId when available, else the
        // published id constant.
        if self.ai_chat_busy
            && !ready
            && !self.ai_text_redirected
            && !href.is_empty()
            && !href.contains("about:blank")
        {
            let pid = if public_id.is_empty() {
                AI_TEXT_PUBLIC_ID
            } else {
                public_id
            };
            let want_host = format!("{pid}.perchance.org");
            if !href.contains(&want_host) {
                self.ai_text_redirected = true;
                if let Some(ctrl) = self.controllers.borrow().get(AI_TEXT_CTRL_ID).cloned() {
                    ctrl.enable_focus_emulation(); ctrl.install_document_script(AI_WEBDRIVER_SPOOF_JS);
                    ctrl.navigate(&format!(
                        "https://{want_host}/browserin-text-generator?allow_direct_iframe_view=1"
                    ));
                }
            }
        }
        // Send-on-ready: the shell poll observed the generator's AI
        // plugin callable, so deliver the queued prompt now (once).
        if self.ai_chat_busy
            && plugin
            && !self.ai_text_sent
            && self.ai_pending_text_prompt.is_some()
        {
            let prompt = self.ai_pending_text_prompt.take().unwrap_or_default();
            if let Some(ctrl) = self.controllers.borrow().get(AI_TEXT_CTRL_ID).cloned() {
                ctrl.execute_script(&ai_text_send_now_js(&prompt));
            }
            self.ai_text_sent = true;
        }
        if !output.is_empty() {
            if let Some(last) = self.ai_chat.iter_mut().rev().find(|e| !e.user) {
                last.text = output.to_string();
            }
        }
        if terminal {
            self.stop_ai_poll_if_idle();
        }
        if self.drawer.is_some() {
            self.sync_drawer(false);
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn handle_ai_image_state(&mut self, status: &str, ready: bool, plugin: bool, images: &[String], href: &str, public_id: &str, webdriver: bool, note: &str) {
        match status {
            "done" => {
                // `done` with no images yet: keep polling; the next
                // shell poll tick will fetch the finished <img>s.
                if !images.is_empty() {
                    self.handle_ai_image_done("done", images);
                }
                return;
            }
            "error" | "stopped" => {
                self.handle_ai_image_done(status, &[]);
                return;
            }
            "generating" | "loading" => {
                self.ai_image_busy = true;
                let surface = if self.ai_image_visible { " ·surface:visible" } else { "" };
                self.ai_image_status = if note.is_empty() {
                    format!("Membuat gambar… ({status})")
                } else {
                    format!("Membuat gambar… ({status}, {note}{surface})")
                };
                // The generator appends the finished <img> before
                // its own bookkeeping (img.decode()/state) runs;
                // if that later step stalls in the hidden 1x1
                // controller, harvest the image straight from
                // the DOM poll instead of waiting for `done`.
                if !images.is_empty() {
                    self.handle_ai_image_done("done", images);
                    return;
                }
            }
            _ => {
                if self.ai_image_busy && !images.is_empty() {
                    self.handle_ai_image_done("done", images);
                    return;
                }
                if self.ai_image_busy {
                    self.ai_image_status = if !ready {
                        let host = ai_host_label(href);
                        if host.is_empty() || host == "about:blank" {
                            "Memuat generator AI...".to_string()
                        } else {
                            format!("Memuat generator AI… ({host}, wd={})", if webdriver { "on" } else { "off" })
                        }
                    } else if !plugin {
                        "Menunggu plugin AI generator...".to_string()
                    } else if self.ai_image_sent {
                        if status.is_empty() {
                            "Membuat gambar...".to_string()
                        } else if note.is_empty() {
                            format!("Membuat gambar… ({status})")
                        } else {
                            format!("Membuat gambar… ({status}, {note})")
                        }
                    } else {
                        "Mengirim ke AI...".to_string()
                    };
                }
            }
        }
        // One retry to the canonical host (see the text handler).
        if self.ai_image_busy
            && !ready
            && !self.ai_image_redirected
            && !href.is_empty()
            && !href.contains("about:blank")
        {
            let pid = if public_id.is_empty() {
                AI_IMAGE_PUBLIC_ID
            } else {
                public_id
            };
            let want_host = format!("{pid}.perchance.org");
            if !href.contains(&want_host) {
                self.ai_image_redirected = true;
                if let Some(ctrl) = self.controllers.borrow().get(AI_IMAGE_CTRL_ID).cloned() {
                    ctrl.enable_focus_emulation(); ctrl.install_document_script(AI_WEBDRIVER_SPOOF_JS);
                    ctrl.navigate(&format!(
                        "https://{want_host}/browserin-img-generator?allow_direct_iframe_view=1"
                    ));
                }
            }
        }
        // Generate-on-ready (once per request).
        if self.ai_image_busy && plugin && !self.ai_image_sent {
            self.set_ai_image_visible(true);
            if let Some(ctrl) = self.controllers.borrow().get(AI_IMAGE_CTRL_ID).cloned() {
                ctrl.execute_script(&ai_image_generate_js(&self.ai_last_image_prompt.clone()));
            }
            self.ai_image_sent = true;
        }
        if self.drawer.is_some() {
            self.sync_drawer(false);
        }
    }

    pub(super) fn save_ai_image(&self, bytes: &[u8], ext: &str, idx: usize) -> Result<String, String> {
        let dir = self.core.effective_downloads_dir().join("browserin-ai");
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let name = format!("ai-{}-{idx}.{ext}", unix_now_ms());
        let path = dir.join(name);
        std::fs::write(&path, bytes).map_err(|e| e.to_string())?;
        Ok(path.display().to_string())
    }

    pub(super) fn handle_ai_image_done(&mut self, status: &str, images: &[String]) {
        self.disarm_ai_watchdog();
        self.set_ai_image_visible(false);
        self.ai_image_busy = false;
        self.ai_image_status = match status {
            "done" => "Selesai".to_string(),
            "stopped" => "Dihentikan".to_string(),
            _ => "Gagal".to_string(),
        };
        let mut saved: Vec<String> = Vec::new();
        for (i, data_url) in images.iter().enumerate() {
            match decode_image_data_url(data_url) {
                Some((bytes, ext)) => match self.save_ai_image(&bytes, ext, i) {
                    Ok(path) => saved.push(path),
                    Err(e) => eprintln!("AI image: gagal menyimpan hasil: {e}"),
                },
                None => eprintln!("AI image: data URL hasil tidak valid"),
            }
        }
        if saved.is_empty() {
            if let Some(last) = self.ai_images.last_mut() {
                last.status = self.ai_image_status.clone();
                if last.file_path.is_none() && status == "done" {
                    last.status = "Gagal menyimpan gambar".to_string();
                }
            }
        } else {
            for path in saved {
                let reuse = self
                    .ai_images
                    .last()
                    .is_some_and(|e| e.file_path.is_none() && e.status != "Selesai");
                if reuse {
                    let last = self.ai_images.last_mut().unwrap();
                    last.status = "Selesai".to_string();
                    last.file_path = Some(path);
                } else {
                    self.ai_images.push(AiImageEntry {
                        prompt: self.ai_last_image_prompt.clone(),
                        status: "Selesai".to_string(),
                        file_path: Some(path),
                    });
                }
            }
        }
        self.stop_ai_poll_if_idle();
        if self.drawer.is_some() {
            self.sync_drawer(false);
        }
    }

    pub(super) fn handle_ai_page_text(
        &mut self,
        tab_id: &str,
        title: &str,
        url: &str,
        text: &str,
        has_selection: bool,
    ) {
        let Some(pend) = self.pending_ai_context.take() else {
            return;
        };
        if pend.source_tab_id != tab_id {
            // Stale reply (user already navigated / another request won).
            return;
        }
        match pend.mode {
            AiContextMode::Text => {
                let intro = if has_selection {
                    "Berikut teks terpilih dari sebuah halaman web. Ringkas teks ini dan sebutkan poin-poin pentingnya dalam Bahasa Indonesia."
                } else {
                    "Ringkas halaman web berikut dan sebutkan poin-poin pentingnya dalam Bahasa Indonesia."
                };
                let prompt = format!("{intro}\n\nURL: {url}\nJudul: {title}\n\n---\n{text}");
                self.ai_subtab = AiSubTab::Chat;
                self.drawer = Some(DrawerTab::AiAssistant);
                self.ai_send_chat(&prompt);
            }
            AiContextMode::Image => {
                let basis = if has_selection {
                    text.chars().take(300).collect::<String>()
                } else if !title.trim().is_empty() {
                    title.to_string()
                } else {
                    text.chars().take(300).collect::<String>()
                };
                let prompt = format!(
                    "Digital illustration inspired by this web page: {basis}"
                );
                self.ai_subtab = AiSubTab::Image;
                self.drawer = Some(DrawerTab::AiAssistant);
                self.ai_send_image(&prompt);
            }
        }
    }
}
