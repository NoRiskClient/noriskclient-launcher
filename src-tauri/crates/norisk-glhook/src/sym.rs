use std::ffi::{c_char, c_void, CStr};
use std::ptr::null_mut;
use std::sync::OnceLock;

pub type DlsymFn = unsafe extern "C" fn(*mut c_void, *const c_char) -> *mut c_void;

static REAL_DLSYM: OnceLock<usize> = OnceLock::new();

pub const GLX_LIBS: &[&CStr] = &[c"libGLX.so.0", c"libGL.so.1"];
pub const EGL_LIBS: &[&CStr] = &[c"libEGL.so.1", c"libEGL.so"];
pub const GL_LIBS: &[&CStr] = &[c"libOpenGL.so.0", c"libGL.so.1", c"libGLESv2.so.2"];

pub fn real_dlsym() -> DlsymFn {
    let addr = *REAL_DLSYM.get_or_init(|| unsafe {
        for version in [c"GLIBC_2.34", c"GLIBC_2.2.5", c"GLIBC_2.17", c"GLIBC_2.0"] {
            let f = libc::dlvsym(libc::RTLD_NEXT, c"dlsym".as_ptr(), version.as_ptr());
            if !f.is_null() {
                return f as usize;
            }
        }
        0
    });
    if addr == 0 {
        std::process::abort();
    }
    unsafe { std::mem::transmute::<usize, DlsymFn>(addr) }
}

pub unsafe fn lookup(name: &CStr, libs: &[&CStr]) -> *mut c_void {
    let f = real_dlsym()(libc::RTLD_NEXT, name.as_ptr());
    if !f.is_null() {
        return f;
    }
    for lib in libs {
        let handle = libc::dlopen(lib.as_ptr(), libc::RTLD_NOW | libc::RTLD_NOLOAD);
        if handle.is_null() {
            continue;
        }
        let f = real_dlsym()(handle, name.as_ptr());
        if !f.is_null() {
            return f;
        }
    }
    null_mut()
}

pub fn cached(cell: &OnceLock<usize>, name: &CStr, libs: &[&CStr]) -> usize {
    *cell.get_or_init(|| unsafe { lookup(name, libs) as usize })
}
