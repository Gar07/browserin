use std::cell::RefCell;
use std::os::raw::c_int;
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};

use cef::*;

use crate::state::ShellCommand;

const SHELL_HTML: &[u8] = include_bytes!("shell.html");
const APP_ICON_PNG: &[u8] = include_bytes!("../../../assets/icon.png");
const MAX_API_BODY_BYTES: usize = 1_048_576;

thread_local! {
    static UI_DISPATCH: RefCell<Option<Box<dyn FnMut()>>> = const { RefCell::new(None) };
}

pub fn register_ui_command_dispatcher(handler: Box<dyn FnMut()>) {
    UI_DISPATCH.with(|slot| {
        *slot.borrow_mut() = Some(handler);
    });
}

pub fn clear_ui_command_dispatcher() {
    UI_DISPATCH.with(|slot| {
        *slot.borrow_mut() = None;
    });
}

wrap_task! {
    struct DrainUiCommandsTask {}

    impl Task {
        fn execute(&self) {
            UI_DISPATCH.with(|slot| {
                if let Some(cb) = slot.borrow_mut().as_mut() {
                    cb();
                }
            });
        }
    }
}

pub fn post_ui_drain_task() {
    let mut task = DrainUiCommandsTask::new();
    let _ = post_task(ThreadId::UI, Some(&mut task));
}

wrap_scheme_handler_factory! {
    pub struct ShellSchemeFactory {
        tx: Sender<ShellCommand>,
    }

    impl SchemeHandlerFactory {
        fn create(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            _scheme_name: Option<&CefString>,
            request: Option<&mut Request>,
        ) -> Option<ResourceHandler> {
            let Some(request) = request else {
                return Some(json_response(400, "Bad Request", br#"{"ok":false}"#));
            };
            let url_str = CefString::from(&request.url()).to_string();
            let method = CefString::from(&request.method()).to_string();
            let Ok(parsed) = url::Url::parse(&url_str) else {
                return Some(json_response(400, "Bad Request", br#"{"ok":false}"#));
            };
            if parsed.scheme() != "browserin" || parsed.host_str() != Some("shell") {
                return Some(json_response(404, "Not Found", br#"{"ok":false}"#));
            }

            let path = parsed.path();
            if method.eq_ignore_ascii_case("GET") && (path == "/" || path == "/index.html") {
                return Some(static_response(
                    200,
                    "OK",
                    "text/html",
                    SHELL_HTML.to_vec(),
                ));
            }
            if method.eq_ignore_ascii_case("GET") && path == "/icon.png" {
                return Some(static_response(
                    200,
                    "OK",
                    "image/png",
                    APP_ICON_PNG.to_vec(),
                ));
            }

            if method.eq_ignore_ascii_case("OPTIONS") && path == "/api" {
                return Some(static_response(
                    200,
                    "OK",
                    "application/json",
                    b"{}".to_vec(),
                ));
            }

            if method.eq_ignore_ascii_case("POST") && path == "/api" {
                let body = read_request_body(request);
                if body.len() > MAX_API_BODY_BYTES {
                    return Some(json_response(413, "Payload Too Large", br#"{"ok":false}"#));
                }
                match serde_json::from_slice::<ShellCommand>(&body) {
                    Ok(cmd) => {
                        if self.tx.send(cmd).is_ok() {
                            post_ui_drain_task();
                            return Some(json_response(200, "OK", br#"{"ok":true}"#));
                        }
                        return Some(json_response(503, "Unavailable", br#"{"ok":false}"#));
                    }
                    Err(_) => {
                        return Some(json_response(400, "Bad Request", br#"{"ok":false}"#));
                    }
                }
            }

            Some(json_response(404, "Not Found", br#"{"ok":false}"#))
        }
    }
}

fn read_request_body(request: &Request) -> Vec<u8> {
    let Some(post_data) = request.post_data() else {
        return Vec::new();
    };
    let count = post_data.element_count();
    if count == 0 {
        return Vec::new();
    }
    let mut elements = vec![None; count];
    post_data.elements(Some(&mut elements));
    let mut out = Vec::new();
    for elem in elements.into_iter().flatten() {
        if elem.get_type() == PostdataelementType::BYTES {
            let len = elem.bytes_count();
            if len > 0 && out.len().saturating_add(len) <= MAX_API_BODY_BYTES {
                let mut buf = vec![0_u8; len];
                let read = elem.bytes(len, buf.as_mut_ptr());
                out.extend_from_slice(&buf[..read]);
            }
        }
    }
    out
}

wrap_resource_handler! {
    struct StaticResourceHandler {
        status_code: i32,
        status_text: String,
        mime_type: String,
        bytes: Arc<Vec<u8>>,
        offset: Arc<Mutex<usize>>,
    }

    impl ResourceHandler {
        fn open(
            &self,
            _request: Option<&mut Request>,
            handle_request: Option<&mut c_int>,
            _callback: Option<&mut Callback>,
        ) -> c_int {
            if let Some(hr) = handle_request {
                *hr = 1;
            }
            1
        }

        fn response_headers(
            &self,
            response: Option<&mut Response>,
            response_length: Option<&mut i64>,
            _redirect_url: Option<&mut CefString>,
        ) {
            if let Some(res) = response {
                res.set_status(self.status_code);
                res.set_status_text(Some(&CefString::from(self.status_text.as_str())));
                res.set_mime_type(Some(&CefString::from(self.mime_type.as_str())));
                res.set_charset(Some(&CefString::from("utf-8")));
                res.set_header_by_name(
                    Some(&CefString::from("Access-Control-Allow-Origin")),
                    Some(&CefString::from("browserin://shell")),
                    1,
                );
                res.set_header_by_name(
                    Some(&CefString::from("Access-Control-Allow-Methods")),
                    Some(&CefString::from("GET, POST, OPTIONS")),
                    1,
                );
                res.set_header_by_name(
                    Some(&CefString::from("Access-Control-Allow-Headers")),
                    Some(&CefString::from("Content-Type")),
                    1,
                );
            }
            if let Some(len) = response_length {
                *len = self.bytes.len() as i64;
            }
        }

        fn read(
            &self,
            data_out: *mut u8,
            bytes_to_read: c_int,
            bytes_read: Option<&mut c_int>,
            _callback: Option<&mut ResourceReadCallback>,
        ) -> c_int {
            let Some(out_len) = bytes_read else {
                return 0;
            };
            if bytes_to_read <= 0 || data_out.is_null() {
                *out_len = 0;
                return 0;
            }
            let Ok(mut pos) = self.offset.lock() else {
                *out_len = 0;
                return 0;
            };
            if *pos >= self.bytes.len() {
                *out_len = 0;
                return 0;
            }
            let avail = self.bytes.len() - *pos;
            let count = avail.min(bytes_to_read as usize);
            unsafe {
                std::ptr::copy_nonoverlapping(self.bytes[*pos..].as_ptr(), data_out, count);
            }
            *pos += count;
            *out_len = count as c_int;
            if count > 0 { 1 } else { 0 }
        }
    }
}

fn json_response(status: i32, status_text: &str, body: &[u8]) -> ResourceHandler {
    static_response(status, status_text, "application/json", body.to_vec())
}

fn static_response(
    status: i32,
    status_text: &str,
    mime_type: &str,
    bytes: Vec<u8>,
) -> ResourceHandler {
    StaticResourceHandler::new(
        status,
        status_text.to_owned(),
        mime_type.to_owned(),
        Arc::new(bytes),
        Arc::new(Mutex::new(0)),
    )
}
