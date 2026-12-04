use std::ffi::{c_void, CStr, CString};

use crate::hooks::{real_egl_get_proc, real_glx_get_proc};
use crate::sym::{lookup, GL_LIBS};

pub type GLenum = u32;
pub type GLuint = u32;
pub type GLint = i32;
pub type GLsizei = i32;
pub type GLsync = *const c_void;

pub const VIEWPORT: GLenum = 0x0BA2;
pub const PIXEL_PACK_BUFFER: GLenum = 0x88EB;
pub const PIXEL_PACK_BUFFER_BINDING: GLenum = 0x88ED;
pub const STREAM_READ: GLenum = 0x88E1;
pub const MAP_READ_BIT: GLenum = 0x0001;
pub const MAP_PERSISTENT_BIT: GLenum = 0x0040;
pub const MAP_COHERENT_BIT: GLenum = 0x0080;
pub const BGRA: GLenum = 0x80E1;
pub const UNSIGNED_BYTE: GLenum = 0x1401;
pub const READ_FRAMEBUFFER: GLenum = 0x8CA8;
pub const READ_FRAMEBUFFER_BINDING: GLenum = 0x8CAA;
pub const READ_BUFFER: GLenum = 0x0C02;
pub const BACK: GLenum = 0x0405;
pub const PACK_ALIGNMENT: GLenum = 0x0D05;
pub const PACK_ROW_LENGTH: GLenum = 0x0D02;
pub const SYNC_GPU_COMMANDS_COMPLETE: GLenum = 0x9117;
pub const DRAW_FRAMEBUFFER: GLenum = 0x8CA9;
pub const DRAW_FRAMEBUFFER_BINDING: GLenum = 0x8CA6;
pub const RENDERBUFFER: GLenum = 0x8D41;
pub const RENDERBUFFER_BINDING: GLenum = 0x8CA7;
pub const RGBA8: GLenum = 0x8058;
pub const COLOR_ATTACHMENT0: GLenum = 0x8CE0;
pub const COLOR_BUFFER_BIT: GLenum = 0x4000;
pub const LINEAR: GLenum = 0x2601;
pub const SCISSOR_TEST: GLenum = 0x0C11;
pub const COLOR: GLenum = 0x1800;
pub const ALREADY_SIGNALED: GLenum = 0x911A;
pub const CONDITION_SATISFIED: GLenum = 0x911C;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Api {
    Glx,
    Egl,
}

macro_rules! gl_table {
    ($($field:ident : $name:literal => fn($($arg:ty),*) $(-> $ret:ty)?;)*) => {
        pub struct Gl {
            $(pub $field: unsafe extern "C" fn($($arg),*) $(-> $ret)?,)*
            pub buffer_storage: Option<unsafe extern "C" fn(GLenum, isize, *const c_void, GLenum)>,
        }

        impl Gl {
            pub fn load(api: Api) -> Result<Self, String> {
                unsafe {
                    Ok(Self {
                        $($field: std::mem::transmute::<*mut c_void, unsafe extern "C" fn($($arg),*) $(-> $ret)?>(resolve(api, $name)?),)*
                        buffer_storage: resolve(api, "glBufferStorage").ok().map(|p| std::mem::transmute::<*mut c_void, unsafe extern "C" fn(GLenum, isize, *const c_void, GLenum)>(p)),
                    })
                }
            }
        }
    };
}

gl_table! {
    get_integerv: "glGetIntegerv" => fn(GLenum, *mut GLint);
    gen_buffers: "glGenBuffers" => fn(GLsizei, *mut GLuint);
    delete_buffers: "glDeleteBuffers" => fn(GLsizei, *const GLuint);
    bind_buffer: "glBindBuffer" => fn(GLenum, GLuint);
    buffer_data: "glBufferData" => fn(GLenum, isize, *const c_void, GLenum);
    map_buffer_range: "glMapBufferRange" => fn(GLenum, isize, isize, GLenum) -> *mut c_void;
    unmap_buffer: "glUnmapBuffer" => fn(GLenum) -> u8;
    read_pixels: "glReadPixels" => fn(GLint, GLint, GLsizei, GLsizei, GLenum, GLenum, *mut c_void);
    bind_framebuffer: "glBindFramebuffer" => fn(GLenum, GLuint);
    read_buffer: "glReadBuffer" => fn(GLenum);
    pixel_storei: "glPixelStorei" => fn(GLenum, GLint);
    fence_sync: "glFenceSync" => fn(GLenum, GLenum) -> GLsync;
    client_wait_sync: "glClientWaitSync" => fn(GLsync, GLenum, u64) -> GLenum;
    delete_sync: "glDeleteSync" => fn(GLsync);
    gen_framebuffers: "glGenFramebuffers" => fn(GLsizei, *mut GLuint);
    delete_framebuffers: "glDeleteFramebuffers" => fn(GLsizei, *const GLuint);
    gen_renderbuffers: "glGenRenderbuffers" => fn(GLsizei, *mut GLuint);
    delete_renderbuffers: "glDeleteRenderbuffers" => fn(GLsizei, *const GLuint);
    bind_renderbuffer: "glBindRenderbuffer" => fn(GLenum, GLuint);
    renderbuffer_storage: "glRenderbufferStorage" => fn(GLenum, GLenum, GLsizei, GLsizei);
    framebuffer_renderbuffer: "glFramebufferRenderbuffer" => fn(GLenum, GLenum, GLenum, GLuint);
    blit_framebuffer: "glBlitFramebuffer" => fn(GLint, GLint, GLint, GLint, GLint, GLint, GLint, GLint, u32, GLenum);
    clear_bufferfv: "glClearBufferfv" => fn(GLenum, GLint, *const f32);
    is_enabled: "glIsEnabled" => fn(GLenum) -> u8;
    enable: "glEnable" => fn(GLenum);
    disable: "glDisable" => fn(GLenum);
}

unsafe fn resolve(api: Api, name: &str) -> Result<*mut c_void, String> {
    let cname = CString::new(name).map_err(|e| e.to_string())?;
    let via_context = match api {
        Api::Glx => real_glx_get_proc(),
        Api::Egl => real_egl_get_proc(),
    };
    if let Some(get_proc) = via_context {
        let ptr = get_proc(cname.as_ptr());
        if !ptr.is_null() {
            return Ok(ptr);
        }
    }
    let ptr = lookup(cname.as_c_str(), GL_LIBS);
    if ptr.is_null() {
        return Err(format!("missing {name}"));
    }
    Ok(ptr)
}

pub fn name(api: Api) -> &'static CStr {
    match api {
        Api::Glx => c"glx",
        Api::Egl => c"egl",
    }
}
