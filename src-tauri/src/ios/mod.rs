mod keyboard;
mod look;
mod objc;
mod page_scroll;

use objc2::msg_send;
use objc2::runtime::AnyObject;
use tauri::{AppHandle, Manager, Runtime};

const INSET_ADJUSTMENT_NEVER: isize = 2;

pub fn prepare_webviews_for_app_layout<R: Runtime>(app: &AppHandle<R>) {
    look::hide_keyboard_form_bar();
    for window in app.webview_windows().values() {
        let _ = window.with_webview(|webview| unsafe {
            let view = &*webview.inner().cast::<AnyObject>();
            let scroll: &AnyObject = msg_send![view, scrollView];
            page_scroll::pin_page_scroll_to_top(scroll);
            look::paint_behind_page_dark(view, scroll);
            keyboard::report_keyboard_to_page(view);
            let _: () = msg_send![scroll, setContentInsetAdjustmentBehavior: INSET_ADJUSTMENT_NEVER];
            let _: () = msg_send![scroll, setScrollEnabled: false];
            let _: () = msg_send![scroll, setBounces: false];
            let _: () = msg_send![view, setAllowsBackForwardNavigationGestures: true];
        });
    }
}
