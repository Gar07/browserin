//! Compile network rules with the system WebKit and install them on site views.

use std::{error::Error, path::Path};
use wry::WebView;

#[cfg(target_os = "linux")]
mod native {
    use super::*;
    use gtk::{
        gio::ffi::GAsyncResult,
        glib::{
            self, gobject_ffi,
            translate::{from_glib_full, ToGlibPtr},
        },
    };
    use std::{
        ffi::{c_void, CString},
        os::unix::ffi::OsStrExt,
        ptr::{self, NonNull},
    };
    use webkit2gtk::{ffi, UserContentManager, UserContentManagerExt, WebViewExt};
    use wry::WebViewExtUnix;

    pub struct Rule(NonNull<ffi::WebKitUserContentFilter>);

    impl Drop for Rule {
        fn drop(&mut self) {
            // The successful finish call transfers this reference to the caller.
            unsafe { ffi::webkit_user_content_filter_unref(self.0.as_ptr()) }
        }
    }

    pub struct Target(UserContentManager);

    impl Target {
        pub fn new(view: &WebView) -> Result<Self, &'static str> {
            view.webview()
                .user_content_manager()
                .map(Self)
                .ok_or("Missing WebKit content manager")
        }

        pub fn install(&self, rule: Option<&Rule>) {
            self.0.remove_all_filters();
            if let Some(rule) = rule {
                // WebKit retains the rule for the lifetime of this installation.
                unsafe {
                    ffi::webkit_user_content_manager_add_filter(
                        self.0.to_glib_none().0,
                        rule.0.as_ptr(),
                    );
                }
            }
        }
    }

    pub fn compile<F: FnOnce(Result<Rule, String>) + 'static>(
        directory: &Path,
        rules: String,
        completion: F,
    ) -> Result<(), Box<dyn Error>> {
        unsafe extern "C" fn compiled<F: FnOnce(Result<Rule, String>)>(
            source: *mut gobject_ffi::GObject,
            result: *mut GAsyncResult,
            context: *mut c_void,
        ) {
            // GLib holds the store and calls this completion once on the main context.
            let complete = unsafe { Box::from_raw(context.cast::<F>()) };
            let status = unsafe {
                let mut error = ptr::null_mut();
                let rule = ffi::webkit_user_content_filter_store_save_finish(
                    source.cast(),
                    result,
                    &mut error,
                );
                if !error.is_null() {
                    let error: glib::Error = from_glib_full(error);
                    Err(error.to_string())
                } else {
                    NonNull::new(rule)
                        .map(Rule)
                        .ok_or_else(|| "WebKit returned no compiled rules".into())
                }
            };
            complete(status);
        }

        std::fs::create_dir_all(directory)?;
        let path = CString::new(directory.as_os_str().as_bytes())?;
        let bytes = glib::Bytes::from_owned(rules.into_bytes());
        unsafe {
            let store = ffi::webkit_user_content_filter_store_new(path.as_ptr());
            if store.is_null() {
                return Err("Could not open the WebKit content-rule store".into());
            }
            let context = Box::into_raw(Box::new(completion)).cast();
            ffi::webkit_user_content_filter_store_save(
                store,
                c"browserin".as_ptr(),
                bytes.to_glib_none().0,
                ptr::null_mut(),
                Some(compiled::<F>),
                context,
            );
            gobject_ffi::g_object_unref(store.cast());
        }
        Ok(())
    }
}

#[cfg(target_os = "macos")]
mod native {
    use super::*;
    use block2::RcBlock;
    use objc2::{rc::Retained, MainThreadMarker};
    use objc2_foundation::{NSError, NSString, NSURL};
    use objc2_web_kit::{WKContentRuleList, WKContentRuleListStore, WKUserContentController};
    use std::cell::RefCell;
    use wry::WebViewExtMacOS;

    pub type Rule = Retained<WKContentRuleList>;

    pub struct Target(Retained<WKUserContentController>);

    impl Target {
        pub fn new(view: &WebView) -> Result<Self, &'static str> {
            // Called only on the main thread that owns the view.
            Ok(Self(unsafe {
                view.webview().configuration().userContentController()
            }))
        }

        pub fn install(&self, rule: Option<&Rule>) {
            // A companion can share the primary controller. Replacing its list is idempotent.
            unsafe {
                self.0.removeAllContentRuleLists();
                if let Some(rule) = rule {
                    self.0.addContentRuleList(rule);
                }
            }
        }
    }

    pub fn compile(
        directory: &Path,
        rules: String,
        completion: impl FnOnce(Result<Rule, String>) + 'static,
    ) -> Result<(), Box<dyn Error>> {
        let main = MainThreadMarker::new().ok_or("WebKit needs the main thread")?;
        std::fs::create_dir_all(directory)?;
        let path = NSString::from_str(directory.to_str().ok_or("Rule store path is not UTF-8")?);
        let url = NSURL::fileURLWithPath_isDirectory(&path, true);
        let store = unsafe { WKContentRuleListStore::storeWithURL(Some(&url), main) }
            .ok_or("Could not open the WebKit content-rule store")?;
        let completion = RefCell::new(Some(completion));
        let compiled = RcBlock::new(move |rule: *mut WKContentRuleList, error: *mut NSError| {
            if let Some(complete) = completion.borrow_mut().take() {
                // The callback arguments are valid for this call. Retain the rule for installation.
                let status = unsafe {
                    if let Some(error) = error.as_ref() {
                        Err(error.localizedDescription().to_string())
                    } else {
                        Retained::retain(rule)
                            .ok_or_else(|| "WebKit returned no compiled rules".into())
                    }
                };
                complete(status);
            }
        });
        let identifier = NSString::from_str("browserin");
        let rules = NSString::from_str(&rules);
        unsafe {
            store.compileContentRuleListForIdentifier_encodedContentRuleList_completionHandler(
                Some(&identifier),
                Some(&rules),
                Some(&compiled),
            );
        }
        Ok(())
    }
}

pub use native::{compile, Rule, Target};
