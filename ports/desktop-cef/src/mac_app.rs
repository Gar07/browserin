use std::cell::Cell;

use cef::application_mac::{CefAppProtocol, CrAppControlProtocol, CrAppProtocol};
use objc2::rc::Retained;
use objc2::runtime::Bool;
use objc2::{define_class, msg_send, ClassType, DefinedClass, MainThreadOnly};
use objc2_app_kit::{NSApplication, NSEvent};
use objc2_foundation::MainThreadMarker;

#[derive(Default)]
pub struct BrowserinAppIvars {
    handling_send_event: Cell<bool>,
}

define_class!(
    #[unsafe(super(NSApplication))]
    #[thread_kind = MainThreadOnly]
    #[ivars = BrowserinAppIvars]
    pub struct BrowserinMacApplication;

    unsafe impl CefAppProtocol for BrowserinMacApplication {}

    unsafe impl CrAppControlProtocol for BrowserinMacApplication {
        #[unsafe(method(setHandlingSendEvent:))]
        unsafe fn set_handling_send_event(&self, handling_send_event: Bool) {
            self.ivars()
                .handling_send_event
                .set(handling_send_event.as_bool());
        }
    }

    unsafe impl CrAppProtocol for BrowserinMacApplication {
        #[unsafe(method(isHandlingSendEvent))]
        unsafe fn is_handling_send_event(&self) -> Bool {
            Bool::new(self.ivars().handling_send_event.get())
        }
    }

    impl BrowserinMacApplication {
        #[unsafe(method(sendEvent:))]
        fn send_event(&self, event: &NSEvent) {
            let prev = self.ivars().handling_send_event.replace(true);
            unsafe {
                let _: () = msg_send![super(self), sendEvent: event];
            }
            self.ivars().handling_send_event.set(prev);
        }
    }
);

pub fn ensure_mac_application() {
    let mtm = MainThreadMarker::new().expect("Browserin CEF must start on the macOS main thread");
    let _: Retained<BrowserinMacApplication> =
        unsafe { msg_send![BrowserinMacApplication::class(), sharedApplication] };
    let _ = mtm;
}
