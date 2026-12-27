use std::cell::RefCell;
use std::ffi::{c_int, c_uint, c_ulong, c_void};
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use norisk_frameshm::monotonic_ns;

use crate::gl::{self, Api, Gl, GLint, GLsync, GLuint};
use crate::link::{self, Job, Link, SIZE_CHECK_EVERY, SLOTS};
use crate::sym::{cached, EGL_LIBS, GLX_LIBS};

const GLX_WIDTH: c_int = 0x801D;
const GLX_HEIGHT: c_int = 0x801E;
const EGL_WIDTH: c_int = 0x3057;
const EGL_HEIGHT: c_int = 0x3056;

type GlxQueryDrawableFn = unsafe extern "C" fn(*mut c_void, c_ulong, c_int, *mut c_uint);
type EglQuerySurfaceFn = unsafe extern "C" fn(*mut c_void, *mut c_void, c_int, *mut c_int) -> c_uint;

static GLX_QUERY_DRAWABLE: OnceLock<usize> = OnceLock::new();
static EGL_QUERY_SURFACE: OnceLock<usize> = OnceLock::new();

#[derive(Clone, Copy)]
pub enum Surface {
    Glx { display: *mut c_void, drawable: c_ulong },
    Egl { display: *mut c_void, surface: *mut c_void },
}

impl Surface {
    fn api(&self) -> Api {
        match self {
            Surface::Glx { .. } => Api::Glx,
            Surface::Egl { .. } => Api::Egl,
        }
    }

    unsafe fn size(&self, gl: &Gl) -> (i32, i32) {
        let (w, h) = match *self {
            Surface::Glx { display, drawable } => {
                let addr = cached(&GLX_QUERY_DRAWABLE, c"glXQueryDrawable", GLX_LIBS);
                if addr == 0 {
                    (0, 0)
                } else {
                    let query = std::mem::transmute::<usize, GlxQueryDrawableFn>(addr);
                    let (mut w, mut h) = (0u32, 0u32);
                    query(display, drawable, GLX_WIDTH, &mut w);
                    query(display, drawable, GLX_HEIGHT, &mut h);
                    (w as i32, h as i32)
                }
            }
            Surface::Egl { display, surface } => {
                let addr = cached(&EGL_QUERY_SURFACE, c"eglQuerySurface", EGL_LIBS);
                if addr == 0 {
                    (0, 0)
                } else {
                    let query = std::mem::transmute::<usize, EglQuerySurfaceFn>(addr);
                    let (mut w, mut h) = (0, 0);
                    query(display, surface, EGL_WIDTH, &mut w);
                    query(display, surface, EGL_HEIGHT, &mut h);
                    (w, h)
                }
            }
        };
        if w > 0 && h > 0 {
            return (w, h);
        }
        let mut viewport = [0; 4];
        (gl.get_integerv)(gl::VIEWPORT, viewport.as_mut_ptr());
        (viewport[2], viewport[3])
    }
}

struct Slot {
    pbo: GLuint,
    fence: GLsync,
    mapped: *mut u8,
    busy: Arc<AtomicBool>,
    frame: u64,
    pts_ns: u64,
    flipped: bool,
}

struct Scaler {
    fbo: GLuint,
    rbo: GLuint,
    size: (i32, i32),
    source: (i32, i32),
}

struct State {
    api: Api,
    gl: Gl,
    persistent: bool,
    slots: Vec<Slot>,
    order: Vec<usize>,
    width: i32,
    height: i32,
    frame: u64,
    surface_size: (i32, i32),
    size_checked_at: u64,
    scaler: Option<Scaler>,
    link: Link,
}

enum Cell {
    Uninit,
    Disabled,
    Ready(Box<State>),
}

thread_local! {
    static STATE: RefCell<Cell> = const { RefCell::new(Cell::Uninit) };
}

pub fn on_swap(surface: Surface) {
    if link::disabled() {
        return;
    }
    let captured = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        STATE.with(|cell| {
            let mut cell = cell.borrow_mut();
            if let Cell::Uninit = *cell {
                *cell = init(surface.api());
            }
            if let Cell::Ready(state) = &mut *cell {
                if state.api == surface.api() {
                    unsafe { state.capture(surface) };
                }
            }
        });
    }));
    if captured.is_err() {
        let _ = STATE.try_with(|cell| {
            if let Ok(mut cell) = cell.try_borrow_mut() {
                *cell = Cell::Disabled;
            }
        });
    }
}

fn init(api: Api) -> Cell {
    let log_path = link::log_path();
    let gl = match Gl::load(api) {
        Ok(gl) => gl,
        Err(err) => {
            link::log_line(&log_path, &format!("[nrc-glhook] disabled: {err}"));
            return Cell::Disabled;
        }
    };
    let Some(link) = Link::new(log_path.clone()) else {
        link::log_line(&log_path, "[nrc-glhook] disabled: worker thread");
        return Cell::Disabled;
    };
    let persistent = gl.buffer_storage.is_some() && std::env::var_os("NRC_GLHOOK_NO_PERSISTENT").is_none();
    link.log(&format!("attached api={:?} pid={} persistent={persistent}", gl::name(api), std::process::id()));
    Cell::Ready(Box::new(State {
        api,
        gl,
        persistent,
        slots: Vec::new(),
        order: Vec::new(),
        width: 0,
        height: 0,
        frame: 0,
        surface_size: (0, 0),
        size_checked_at: 0,
        scaler: None,
        link,
    }))
}

struct Saved {
    pack_buffer: GLint,
    read_framebuffer: GLint,
    draw_framebuffer: GLint,
    renderbuffer: GLint,
    scissor: bool,
    read_buffer: GLint,
    pack_alignment: GLint,
    pack_row_length: GLint,
}

impl State {
    unsafe fn save(&self) -> Saved {
        let gl = &self.gl;
        let mut saved = Saved {
            pack_buffer: 0,
            read_framebuffer: 0,
            draw_framebuffer: 0,
            renderbuffer: 0,
            scissor: false,
            read_buffer: 0,
            pack_alignment: 4,
            pack_row_length: 0,
        };
        (gl.get_integerv)(gl::PIXEL_PACK_BUFFER_BINDING, &mut saved.pack_buffer);
        (gl.get_integerv)(gl::READ_FRAMEBUFFER_BINDING, &mut saved.read_framebuffer);
        if self.link.target().0 > 0 {
            (gl.get_integerv)(gl::DRAW_FRAMEBUFFER_BINDING, &mut saved.draw_framebuffer);
            (gl.get_integerv)(gl::RENDERBUFFER_BINDING, &mut saved.renderbuffer);
            saved.scissor = (gl.is_enabled)(gl::SCISSOR_TEST) != 0;
        }
        (gl.get_integerv)(gl::READ_BUFFER, &mut saved.read_buffer);
        (gl.get_integerv)(gl::PACK_ALIGNMENT, &mut saved.pack_alignment);
        (gl.get_integerv)(gl::PACK_ROW_LENGTH, &mut saved.pack_row_length);
        saved
    }

    unsafe fn restore(&self, saved: &Saved) {
        let gl = &self.gl;
        if self.link.target().0 > 0 {
            (gl.bind_framebuffer)(gl::DRAW_FRAMEBUFFER, saved.draw_framebuffer as GLuint);
            (gl.bind_renderbuffer)(gl::RENDERBUFFER, saved.renderbuffer as GLuint);
            if saved.scissor {
                (gl.enable)(gl::SCISSOR_TEST);
            }
        }
        (gl.bind_framebuffer)(gl::READ_FRAMEBUFFER, saved.read_framebuffer as GLuint);
        (gl.read_buffer)(saved.read_buffer as u32);
        (gl.pixel_storei)(gl::PACK_ALIGNMENT, saved.pack_alignment);
        (gl.pixel_storei)(gl::PACK_ROW_LENGTH, saved.pack_row_length);
        (gl.bind_buffer)(gl::PIXEL_PACK_BUFFER, saved.pack_buffer as GLuint);
    }

    unsafe fn release_scaler(&mut self) {
        if let Some(scaler) = self.scaler.take() {
            (self.gl.delete_framebuffers)(1, &scaler.fbo);
            (self.gl.delete_renderbuffers)(1, &scaler.rbo);
        }
    }

    unsafe fn scale(&mut self, source: (i32, i32), out: (i32, i32)) -> GLuint {
        if self.scaler.as_ref().is_some_and(|scaler| scaler.size != out) {
            self.release_scaler();
        }
        let gl = &self.gl;
        let scaler = self.scaler.get_or_insert_with(|| {
            let (mut fbo, mut rbo) = (0, 0);
            (gl.gen_renderbuffers)(1, &mut rbo);
            (gl.bind_renderbuffer)(gl::RENDERBUFFER, rbo);
            (gl.renderbuffer_storage)(gl::RENDERBUFFER, gl::RGBA8, out.0, out.1);
            (gl.gen_framebuffers)(1, &mut fbo);
            (gl.bind_framebuffer)(gl::DRAW_FRAMEBUFFER, fbo);
            (gl.framebuffer_renderbuffer)(gl::DRAW_FRAMEBUFFER, gl::COLOR_ATTACHMENT0, gl::RENDERBUFFER, rbo);
            Scaler { fbo, rbo, size: out, source: (0, 0) }
        });
        (gl.disable)(gl::SCISSOR_TEST);
        (gl.bind_framebuffer)(gl::READ_FRAMEBUFFER, 0);
        (gl.read_buffer)(gl::BACK);
        (gl.bind_framebuffer)(gl::DRAW_FRAMEBUFFER, scaler.fbo);
        if scaler.source != source {
            let black = [0.0f32, 0.0, 0.0, 1.0];
            (gl.clear_bufferfv)(gl::COLOR, 0, black.as_ptr());
            scaler.source = source;
        }
        let scale = (out.0 as f64 / source.0 as f64).min(out.1 as f64 / source.1 as f64);
        let width = ((source.0 as f64 * scale).round() as i32).clamp(1, out.0);
        let height = ((source.1 as f64 * scale).round() as i32).clamp(1, out.1);
        let x = (out.0 - width) / 2;
        let y = (out.1 - height) / 2;
        (gl.blit_framebuffer)(0, 0, source.0, source.1, x, y + height, x + width, y, gl::COLOR_BUFFER_BIT, gl::LINEAR);
        scaler.fbo
    }

    unsafe fn wait_idle(&self) {
        let deadline = Instant::now() + Duration::from_millis(250);
        while self.slots.iter().any(|slot| slot.busy.load(Ordering::Acquire)) && Instant::now() < deadline {
            std::thread::sleep(Duration::from_micros(200));
        }
    }

    unsafe fn release_slots(&mut self) {
        self.wait_idle();
        let gl = &self.gl;
        let mut leaked = 0;
        for slot in self.slots.drain(..) {
            if !slot.fence.is_null() {
                (gl.delete_sync)(slot.fence);
            }
            if slot.busy.load(Ordering::Acquire) {
                leaked += 1;
                continue;
            }
            if !slot.mapped.is_null() {
                (gl.bind_buffer)(gl::PIXEL_PACK_BUFFER, slot.pbo);
                (gl.unmap_buffer)(gl::PIXEL_PACK_BUFFER);
            }
            (gl.delete_buffers)(1, &slot.pbo);
        }
        self.order.clear();
        if leaked > 0 {
            self.link.log(&format!("kept {leaked} buffers mapped because the copy thread still reads them"));
        }
    }

    unsafe fn resize(&mut self, width: i32, height: i32) {
        self.release_slots();
        let gl = &self.gl;
        let bytes = width as isize * height as isize * 4;
        let flags = gl::MAP_READ_BIT | gl::MAP_PERSISTENT_BIT | gl::MAP_COHERENT_BIT;
        let mut persistent = self.persistent;
        for _ in 0..SLOTS {
            let mut pbo = 0;
            (gl.gen_buffers)(1, &mut pbo);
            (gl.bind_buffer)(gl::PIXEL_PACK_BUFFER, pbo);
            let mut mapped = null_mut();
            if let (true, Some(storage)) = (persistent, gl.buffer_storage) {
                storage(gl::PIXEL_PACK_BUFFER, bytes, null(), flags);
                mapped = (gl.map_buffer_range)(gl::PIXEL_PACK_BUFFER, 0, bytes, flags) as *mut u8;
                if mapped.is_null() {
                    persistent = false;
                    (gl.delete_buffers)(1, &pbo);
                    (gl.gen_buffers)(1, &mut pbo);
                    (gl.bind_buffer)(gl::PIXEL_PACK_BUFFER, pbo);
                }
            }
            if mapped.is_null() {
                (gl.buffer_data)(gl::PIXEL_PACK_BUFFER, bytes, null(), gl::STREAM_READ);
            }
            self.slots.push(Slot { pbo, fence: null(), mapped, busy: Arc::new(AtomicBool::new(false)), frame: 0, pts_ns: 0, flipped: true });
        }
        if persistent != self.persistent {
            self.persistent = persistent;
            self.link.log("persistent mapping unavailable, using map fallback");
        }
        self.width = width;
        self.height = height;
        self.link.log(&format!("surface {width}x{height} persistent={}", self.persistent));
    }

    unsafe fn dispatch(&mut self, index: usize) {
        let (width, height) = (self.width as u32, self.height as u32);
        let frame = self.slots[index].frame;
        if self.slots[index].mapped.is_null() {
            self.copy_inline(index);
            return;
        }
        let slot = &self.slots[index];
        let job = Job { ptr: slot.mapped as usize, width, height, frame, pts_ns: slot.pts_ns, flipped: slot.flipped, busy: slot.busy.clone() };
        self.link.dispatch(job);
    }

    unsafe fn copy_inline(&mut self, index: usize) {
        let gl = &self.gl;
        let slot = &self.slots[index];
        let bytes = self.width as isize * self.height as isize * 4;
        (gl.bind_buffer)(gl::PIXEL_PACK_BUFFER, slot.pbo);
        let ptr = (gl.map_buffer_range)(gl::PIXEL_PACK_BUFFER, 0, bytes, gl::MAP_READ_BIT);
        if ptr.is_null() {
            self.link.dropped();
            return;
        }
        let data = std::slice::from_raw_parts(ptr as *const u8, bytes as usize);
        self.link.write_now(data, self.width as u32, self.height as u32, slot.frame, slot.pts_ns, slot.flipped);
        (gl.unmap_buffer)(gl::PIXEL_PACK_BUFFER);
    }

    unsafe fn harvest(&mut self) {
        let mut remaining = Vec::with_capacity(self.order.len());
        let pending = std::mem::take(&mut self.order);
        let mut blocked = false;
        for index in pending {
            let fence = self.slots[index].fence;
            if blocked || fence.is_null() {
                remaining.push(index);
                continue;
            }
            let status = (self.gl.client_wait_sync)(fence, 0, 0);
            if status != gl::ALREADY_SIGNALED && status != gl::CONDITION_SATISFIED {
                blocked = true;
                remaining.push(index);
                continue;
            }
            (self.gl.delete_sync)(fence);
            self.slots[index].fence = null();
            self.dispatch(index);
        }
        self.order = remaining;
    }

    fn free_slot(&self) -> Option<usize> {
        self.slots.iter().position(|slot| slot.fence.is_null() && !slot.busy.load(Ordering::Acquire))
    }

    unsafe fn capture(&mut self, surface: Surface) {
        let started = Instant::now();
        self.link.refresh(self.frame);
        if !self.link.wants_frames() {
            self.frame += 1;
            return;
        }
        let pts_ns = monotonic_ns();
        let saved = self.save();
        if self.surface_size.0 <= 0 || self.frame >= self.size_checked_at + SIZE_CHECK_EVERY {
            self.surface_size = surface.size(&self.gl);
            self.size_checked_at = self.frame;
        }
        let source = self.surface_size;
        let scaled = self.link.target().0 > 0;
        let (width, height) = if scaled { self.link.target() } else { source };
        if source.0 > 0 && source.1 > 0 {
            if width != self.width || height != self.height {
                self.resize(width, height);
            }
            self.harvest();
            match self.free_slot() {
                Some(index) => {
                    let read_from = if scaled { self.scale(source, (width, height)) } else { 0 };
                    let gl = &self.gl;
                    let slot = &mut self.slots[index];
                    (gl.bind_framebuffer)(gl::READ_FRAMEBUFFER, read_from);
                    (gl.read_buffer)(if scaled { gl::COLOR_ATTACHMENT0 } else { gl::BACK });
                    (gl.pixel_storei)(gl::PACK_ALIGNMENT, 4);
                    (gl.pixel_storei)(gl::PACK_ROW_LENGTH, 0);
                    (gl.bind_buffer)(gl::PIXEL_PACK_BUFFER, slot.pbo);
                    (gl.read_pixels)(0, 0, width, height, gl::BGRA, gl::UNSIGNED_BYTE, null_mut());
                    slot.fence = (gl.fence_sync)(gl::SYNC_GPU_COMMANDS_COMPLETE, 0);
                    slot.frame = self.frame;
                    slot.pts_ns = pts_ns;
                    slot.flipped = !scaled;
                    self.order.push(index);
                    self.link.issued();
                }
                None => self.link.dropped(),
            }
        }
        self.restore(&saved);
        self.frame += 1;
        self.link.finish_frame(started.elapsed(), &format!("{:?}", self.api), self.width, self.height);
    }
}
