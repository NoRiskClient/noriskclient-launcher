use objc2::msg_send;
use objc2::runtime::AnyObject;
use tauri::{AppHandle, Manager, Runtime};

const INSET_ADJUSTMENT_NEVER: isize = 2;

pub fn extend_webviews_under_safe_area<R: Runtime>(app: &AppHandle<R>) {
    for window in app.webview_windows().values() {
        let _ = window.with_webview(|webview| unsafe {
            let view = &*webview.inner().cast::<AnyObject>();
            let scroll: &AnyObject = msg_send![view, scrollView];
            let _: () = msg_send![scroll, setContentInsetAdjustmentBehavior: INSET_ADJUSTMENT_NEVER];
        });
    }
}
