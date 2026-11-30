use objc2::msg_send;
use objc2::runtime::{AnyClass, AnyObject, Imp, Sel};
use objc2::sel;
use std::sync::Once;
use tauri::{AppHandle, Manager, Runtime};

const INSET_ADJUSTMENT_NEVER: isize = 2;

pub fn prepare_webviews_for_app_layout<R: Runtime>(app: &AppHandle<R>) {
    hide_keyboard_form_bar();
    for window in app.webview_windows().values() {
        let _ = window.with_webview(|webview| unsafe {
            let view = &*webview.inner().cast::<AnyObject>();
            let scroll: &AnyObject = msg_send![view, scrollView];
            let _: () = msg_send![scroll, setContentInsetAdjustmentBehavior: INSET_ADJUSTMENT_NEVER];
            let _: () = msg_send![scroll, setScrollEnabled: false];
            let _: () = msg_send![scroll, setBounces: false];
            let _: () = msg_send![view, setAllowsBackForwardNavigationGestures: true];
        });
    }
}

extern "C-unwind" fn no_input_accessory_view(_this: *mut AnyObject, _cmd: Sel) -> *mut AnyObject {
    std::ptr::null_mut()
}

fn hide_keyboard_form_bar() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let Some(content_view) = AnyClass::get(c"WKContentView") else {
            return;
        };
        let Some(method) = content_view.instance_method(sel!(inputAccessoryView)) else {
            return;
        };
        unsafe {
            let replacement: Imp = std::mem::transmute(
                no_input_accessory_view as extern "C-unwind" fn(*mut AnyObject, Sel) -> *mut AnyObject,
            );
            method.set_implementation(replacement);
        }
    });
}
