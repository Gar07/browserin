use super::*;

pub(crate) struct EnvCache {
    pub(super) envs: RefCell<HashMap<String, ICoreWebView2Environment>>,
    pub(super) live_dirs: RefCell<HashSet<String>>,
    pub(super) closing_envs: RefCell<HashMap<String, (ICoreWebView2Environment, i64)>>,
    pub pending_downloads: RefCell<HashMap<String, PendingWebViewDownload>>,
    pub webview_dl_ops: RefCell<HashMap<String, ICoreWebView2DownloadOperation>>,
}

impl EnvCache {
    pub fn new() -> Self {
        Self {
            envs: RefCell::new(HashMap::new()),
            live_dirs: RefCell::new(HashSet::new()),
            closing_envs: RefCell::new(HashMap::new()),
            pending_downloads: RefCell::new(HashMap::new()),
            webview_dl_ops: RefCell::new(HashMap::new()),
        }
    }

    pub fn pause_webview_download(&self, dl_id: &str) -> bool {
        if let Some(op) = self.webview_dl_ops.borrow().get(dl_id) {
            return unsafe { op.Pause().is_ok() };
        }
        false
    }

    pub fn resume_webview_download(&self, dl_id: &str) -> bool {
        if let Some(op) = self.webview_dl_ops.borrow().get(dl_id) {
            return unsafe { op.Resume().is_ok() };
        }
        false
    }

    pub fn cancel_webview_download(&self, dl_id: &str) -> bool {
        if let Some(op) = self.webview_dl_ops.borrow_mut().remove(dl_id) {
            return unsafe { op.Cancel().is_ok() };
        }
        false
    }

    pub fn is_live(&self, data_dir: &str) -> bool {
        self.live_dirs.borrow().contains(data_dir)
    }

    pub fn mark_exited(&self, data_dir: &str) {
        self.live_dirs.borrow_mut().remove(data_dir);
        self.invalidate(data_dir);
        if let Some((env, token)) = self.closing_envs.borrow_mut().remove(data_dir) {
            unsafe {
                if let Ok(env5) = env.cast::<ICoreWebView2Environment5>() {
                    let _ = env5.remove_BrowserProcessExited(token);
                }
            }
        }
    }

    pub fn invalidate(&self, data_dir: &str) {
        let prefix = format!("{data_dir}|");
        self.envs
            .borrow_mut()
            .retain(|k, _| !k.starts_with(&prefix));
    }

    pub fn clear_all(&self) {
        self.pending_downloads.borrow_mut().clear();
        self.webview_dl_ops.borrow_mut().clear();
        self.envs.borrow_mut().clear();
        self.live_dirs.borrow_mut().clear();
        for (_, (env, token)) in self.closing_envs.borrow_mut().drain() {
            unsafe {
                if let Ok(env5) = env.cast::<ICoreWebView2Environment5>() {
                    let _ = env5.remove_BrowserProcessExited(token);
                }
            }
        }
    }
}

pub(super) const TRANSPARENT_GIF: [u8; 43] = [
    0x47, 0x49, 0x46, 0x38, 0x39, 0x61, 0x01, 0x00, 0x01, 0x00, 0x80, 0x00, 0x00, 0xff, 0xff,
    0xff, 0x00, 0x00, 0x00, 0x21, 0xf9, 0x04, 0x01, 0x00, 0x00, 0x00, 0x00, 0x2c, 0x00, 0x00,
    0x00, 0x00, 0x01, 0x00, 0x01, 0x00, 0x00, 0x02, 0x02, 0x44, 0x01, 0x00, 0x3b,
];

pub(super) fn map_webview_resource_type(ctx: COREWEBVIEW2_WEB_RESOURCE_CONTEXT) -> &'static str {
    if ctx == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT {
        "document"
    } else if ctx == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_STYLESHEET {
        "stylesheet"
    } else if ctx == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_IMAGE {
        "image"
    } else if ctx == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_SCRIPT {
        "script"
    } else if ctx == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FONT {
        "font"
    } else if ctx == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_MEDIA {
        "media"
    } else if ctx == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_XML_HTTP_REQUEST
        || ctx == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FETCH
    {
        "xmlhttprequest"
    } else if ctx == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_PING {
        "ping"
    } else if ctx == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_WEBSOCKET {
        "websocket"
    } else {
        "other"
    }
}
