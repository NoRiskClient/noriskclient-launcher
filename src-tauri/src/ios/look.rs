use super::objc::replace_method;
use objc2::msg_send;
use objc2::runtime::{AnyClass, AnyObject, Imp, Sel};
use objc2::sel;
use std::sync::Once;

pub unsafe fn paint_behind_page_dark(view: &AnyObject, scroll: &AnyObject) {
    let Some(ui_color) = AnyClass::get(c"UIColor") else {
        return;
    };
    let black: *mut AnyObject = msg_send![ui_color, blackColor];
    let _: () = msg_send![view, setOpaque: false];
    let _: () = msg_send![view, setBackgroundColor: black];
    let _: () = msg_send![scroll, setBackgroundColor: black];
    let responds: bool = msg_send![view, respondsToSelector: sel!(setUnderPageBackgroundColor:)];
    if responds {
        let _: () = msg_send![view, setUnderPageBackgroundColor: black];
    }
}

extern "C-unwind" fn no_input_accessory_view(_this: *mut AnyObject, _cmd: Sel) -> *mut AnyObject {
    std::ptr::null_mut()
}

pub fn hide_keyboard_form_bar() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| unsafe {
        let replacement: Imp =
            std::mem::transmute(no_input_accessory_view as extern "C-unwind" fn(*mut AnyObject, Sel) -> *mut AnyObject);
        replace_method(c"WKContentView", sel!(inputAccessoryView), replacement);
    });
}
