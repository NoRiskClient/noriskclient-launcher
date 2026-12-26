use std::ffi::{c_char, c_uint, c_ulong, c_void, CStr};
use std::ptr::null_mut;
use std::sync::OnceLock;

use crate::capture::{self, Surface};
use crate::sym::{self, cached, EGL_LIBS, GLX_LIBS};
use crate::vulkan;

type GlxSwapFn = unsafe extern "C" fn(*mut c_void, c_ulong);
type EglSwapFn = unsafe extern "C" fn(*mut c_void, *mut c_void) -> c_uint;
type GetProcFn = unsafe extern "C" fn(*const c_char) -> *mut c_void;

static REAL_GLX_SWAP: OnceLock<usize> = OnceLock::new();
static REAL_EGL_SWAP: OnceLock<usize> = OnceLock::new();
static REAL_GLX_GPA: OnceLock<usize> = OnceLock::new();
static REAL_GLX_GPA_ARB: OnceLock<usize> = OnceLock::new();
static REAL_EGL_GPA: OnceLock<usize> = OnceLock::new();

fn hooked(name: &CStr) -> Option<*mut c_void> {
    let ptr = match name.to_bytes() {
        b"glXSwapBuffers" => glXSwapBuffers as *const (),
        b"eglSwapBuffers" => eglSwapBuffers as *const (),
        b"glXGetProcAddress" => glXGetProcAddress as *const (),
        b"glXGetProcAddressARB" => glXGetProcAddressARB as *const (),
        b"eglGetProcAddress" => eglGetProcAddress as *const (),
        _ => return None,
    };
    Some(ptr as *mut c_void)
}

pub fn real_glx_get_proc() -> Option<GetProcFn> {
    let addr = cached(&REAL_GLX_GPA_ARB, c"glXGetProcAddressARB", GLX_LIBS);
    let addr = if addr == 0 { cached(&REAL_GLX_GPA, c"glXGetProcAddress", GLX_LIBS) } else { addr };
    (addr != 0).then(|| unsafe { std::mem::transmute::<usize, GetProcFn>(addr) })
}

pub fn real_egl_get_proc() -> Option<GetProcFn> {
    let addr = cached(&REAL_EGL_GPA, c"eglGetProcAddress", EGL_LIBS);
    (addr != 0).then(|| unsafe { std::mem::transmute::<usize, GetProcFn>(addr) })
}

#[no_mangle]
pub unsafe extern "C" fn dlsym(handle: *mut c_void, name: *const c_char) -> *mut c_void {
    if name.is_null() {
        return sym::real_dlsym()(handle, name);
    }
    let asked = CStr::from_ptr(name);
    if let Some(ptr) = hooked(asked) {
        return ptr;
    }
    vulkan::wrap(asked, sym::real_dlsym()(handle, name))
}

unsafe fn forward_get_proc(real: Option<GetProcFn>, name: *const c_char) -> *mut c_void {
    if !name.is_null() {
        if let Some(ptr) = hooked(CStr::from_ptr(name)) {
            return ptr;
        }
    }
    match real {
        Some(f) => f(name),
        None => null_mut(),
    }
}

#[no_mangle]
pub unsafe extern "C" fn glXGetProcAddress(name: *const c_char) -> *mut c_void {
    forward_get_proc(real_glx_get_proc(), name)
}

#[no_mangle]
pub unsafe extern "C" fn glXGetProcAddressARB(name: *const c_char) -> *mut c_void {
    forward_get_proc(real_glx_get_proc(), name)
}

#[no_mangle]
pub unsafe extern "C" fn eglGetProcAddress(name: *const c_char) -> *mut c_void {
    forward_get_proc(real_egl_get_proc(), name)
}

#[no_mangle]
pub unsafe extern "C" fn glXSwapBuffers(display: *mut c_void, drawable: c_ulong) {
    capture::on_swap(Surface::Glx { display, drawable });
    let addr = cached(&REAL_GLX_SWAP, c"glXSwapBuffers", GLX_LIBS);
    if addr != 0 {
        std::mem::transmute::<usize, GlxSwapFn>(addr)(display, drawable);
    }
}

#[no_mangle]
pub unsafe extern "C" fn eglSwapBuffers(display: *mut c_void, surface: *mut c_void) -> c_uint {
    capture::on_swap(Surface::Egl { display, surface });
    let addr = cached(&REAL_EGL_SWAP, c"eglSwapBuffers", EGL_LIBS);
    if addr == 0 {
        return 0;
    }
    std::mem::transmute::<usize, EglSwapFn>(addr)(display, surface)
}
