use super::objc::{replace_method, CGPoint};
use objc2::runtime::{AnyObject, Bool, Imp, Sel};
use objc2::sel;
use std::sync::{Once, OnceLock};

static PAGE_SCROLL_VIEW: OnceLock<usize> = OnceLock::new();
static ORIGINAL_SET_OFFSET: OnceLock<usize> = OnceLock::new();
static ORIGINAL_SET_OFFSET_ANIMATED: OnceLock<usize> = OnceLock::new();

const TOP_LEFT: CGPoint = CGPoint { x: 0.0, y: 0.0 };

fn offset_for(this: *mut AnyObject, requested: CGPoint) -> CGPoint {
    if PAGE_SCROLL_VIEW.get() == Some(&(this as usize)) {
        TOP_LEFT
    } else {
        requested
    }
}

extern "C-unwind" fn pinned_set_offset(this: *mut AnyObject, cmd: Sel, offset: CGPoint) {
    if let Some(original) = ORIGINAL_SET_OFFSET.get() {
        let original: extern "C-unwind" fn(*mut AnyObject, Sel, CGPoint) = unsafe { std::mem::transmute(*original) };
        original(this, cmd, offset_for(this, offset));
    }
}

extern "C-unwind" fn pinned_set_offset_animated(this: *mut AnyObject, cmd: Sel, offset: CGPoint, animated: Bool) {
    if let Some(original) = ORIGINAL_SET_OFFSET_ANIMATED.get() {
        let original: extern "C-unwind" fn(*mut AnyObject, Sel, CGPoint, Bool) = unsafe { std::mem::transmute(*original) };
        original(this, cmd, offset_for(this, offset), animated);
    }
}

pub fn pin_page_scroll_to_top(page_scroll_view: &AnyObject) {
    let _ = PAGE_SCROLL_VIEW.set(page_scroll_view as *const AnyObject as usize);
    static ONCE: Once = Once::new();
    ONCE.call_once(|| unsafe {
        let plain: Imp = std::mem::transmute(pinned_set_offset as extern "C-unwind" fn(*mut AnyObject, Sel, CGPoint));
        if let Some(original) = replace_method(c"WKScrollView", sel!(setContentOffset:), plain) {
            let _ = ORIGINAL_SET_OFFSET.set(original as usize);
        }
        let animated: Imp = std::mem::transmute(
            pinned_set_offset_animated as extern "C-unwind" fn(*mut AnyObject, Sel, CGPoint, Bool),
        );
        if let Some(original) = replace_method(c"WKScrollView", sel!(setContentOffset:animated:), animated) {
            let _ = ORIGINAL_SET_OFFSET_ANIMATED.set(original as usize);
        }
    });
}
