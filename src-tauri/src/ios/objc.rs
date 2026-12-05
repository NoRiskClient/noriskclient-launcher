use objc2::encode::{Encode, Encoding};
use objc2::msg_send;
use objc2::runtime::{AnyClass, AnyObject, Imp, Sel};
use std::ffi::CStr;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct CGPoint {
    pub x: f64,
    pub y: f64,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct CGSize {
    pub width: f64,
    pub height: f64,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct CGRect {
    pub origin: CGPoint,
    pub size: CGSize,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct UIEdgeInsets {
    pub top: f64,
    pub left: f64,
    pub bottom: f64,
    pub right: f64,
}

unsafe impl Encode for CGPoint {
    const ENCODING: Encoding = Encoding::Struct("CGPoint", &[f64::ENCODING, f64::ENCODING]);
}

unsafe impl Encode for CGSize {
    const ENCODING: Encoding = Encoding::Struct("CGSize", &[f64::ENCODING, f64::ENCODING]);
}

unsafe impl Encode for CGRect {
    const ENCODING: Encoding = Encoding::Struct("CGRect", &[CGPoint::ENCODING, CGSize::ENCODING]);
}

unsafe impl Encode for UIEdgeInsets {
    const ENCODING: Encoding =
        Encoding::Struct("UIEdgeInsets", &[f64::ENCODING, f64::ENCODING, f64::ENCODING, f64::ENCODING]);
}

pub unsafe fn replace_method(class: &CStr, selector: Sel, replacement: Imp) -> Option<Imp> {
    let method = AnyClass::get(class)?.instance_method(selector)?;
    Some(method.set_implementation(replacement))
}

pub unsafe fn ns_string(text: &CStr) -> *mut AnyObject {
    let class = AnyClass::get(c"NSString").expect("NSString exists");
    msg_send![class, stringWithUTF8String: text.as_ptr()]
}

pub unsafe fn number_in(info: *mut AnyObject, key: &CStr) -> f64 {
    let value: *mut AnyObject = msg_send![info, objectForKey: ns_string(key)];
    if value.is_null() {
        return 0.0;
    }
    msg_send![value, doubleValue]
}
