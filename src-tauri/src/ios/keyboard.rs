use super::objc::{ns_string, number_in, CGRect, UIEdgeInsets};
use block2::RcBlock;
use objc2::msg_send;
use objc2::runtime::{AnyClass, AnyObject};
use std::ffi::CString;
use std::ptr::NonNull;

fn keyboard_event_script(inset: f64, duration_ms: f64) -> String {
    format!(
        "window.dispatchEvent(new CustomEvent('nrc-keyboard', {{ detail: {{ inset: {inset:.0}, duration: {duration_ms:.0} }} }}));"
    )
}

unsafe fn report(web_view: *mut AnyObject, note: NonNull<AnyObject>) {
    let info: *mut AnyObject = msg_send![note.as_ptr(), userInfo];
    if info.is_null() {
        return;
    }
    let frame_value: *mut AnyObject = msg_send![info, objectForKey: ns_string(c"UIKeyboardFrameEndUserInfoKey")];
    if frame_value.is_null() {
        return;
    }
    let keyboard: CGRect = msg_send![frame_value, CGRectValue];
    let bounds: CGRect = msg_send![web_view, bounds];
    let safe_area: UIEdgeInsets = msg_send![web_view, safeAreaInsets];
    let inset = (bounds.size.height - keyboard.origin.y - safe_area.bottom).max(0.0);
    let duration_ms = number_in(info, c"UIKeyboardAnimationDurationUserInfoKey") * 1000.0;
    let script = CString::new(keyboard_event_script(inset, duration_ms)).unwrap_or_default();
    let _: () = msg_send![web_view, evaluateJavaScript: ns_string(&script), completionHandler: std::ptr::null_mut::<AnyObject>()];
}

pub unsafe fn report_keyboard_to_page(web_view: &AnyObject) {
    let (Some(center_class), Some(queue_class)) = (AnyClass::get(c"NSNotificationCenter"), AnyClass::get(c"NSOperationQueue")) else {
        return;
    };
    let center: *mut AnyObject = msg_send![center_class, defaultCenter];
    let main_queue: *mut AnyObject = msg_send![queue_class, mainQueue];
    let web_view = web_view as *const AnyObject as usize;
    let on_change = RcBlock::new(move |note: NonNull<AnyObject>| report(web_view as *mut AnyObject, note));

    let _: *mut AnyObject = msg_send![
        center,
        addObserverForName: ns_string(c"UIKeyboardWillChangeFrameNotification"),
        object: std::ptr::null_mut::<AnyObject>(),
        queue: main_queue,
        usingBlock: &*on_change
    ];
}
