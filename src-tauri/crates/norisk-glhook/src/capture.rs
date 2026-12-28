use std::cell::RefCell;
use std::ffi::{c_int, c_uint, c_ulong, c_void};
use std::fs::OpenOptions;
use std::io::Write;
use std::path::PathBuf;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{sync_channel, SyncSender, TrySendError};
use std::sync::{Arc, OnceLock, RwLock};
use std::time::{Duration, Instant};

use norisk_frameshm::{monotonic_ns, FrameShm};

use crate::gl::{self, Api, Gl, GLint, GLsync, GLuint};
use crate::sym::{cached, EGL_LIBS, GLX_LIBS};

const SLOTS: usize = 4;
const REPORT_EVERY: Duration = Duration::from_secs(5);
const SIZE_CHECK_EVERY: u64 = 30;
const SHM_RETRY_EVERY: u64 = 120;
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

struct Job {
    ptr: usize,
    width: u32,
    height: u32,
    frame: u64,
    pts_ns: u64,
    flipped: bool,
    dump: Option<PathBuf>,
    busy: Arc<AtomicBool>,
}

#[derive(Default)]
struct WorkerStats {
    copied: AtomicU64,
    copy_ns: AtomicU64,
}

type SharedShm = Arc<RwLock<Option<Arc<FrameShm>>>>;

fn current(shm: &SharedShm) -> Option<Arc<FrameShm>> {
    shm.read().ok().and_then(|guard| guard.clone())
}

struct Worker {
    jobs: SyncSender<Job>,
    shm: SharedShm,
    stats: Arc<WorkerStats>,
}

impl Worker {
    fn spawn(log_path: PathBuf) -> Option<Self> {
        let (jobs, rx) = sync_channel::<Job>(SLOTS);
        let shm: SharedShm = Arc::new(RwLock::new(None));
        let stats = Arc::new(WorkerStats::default());
        let worker_shm = shm.clone();
        let worker_stats = stats.clone();
        std::thread::Builder::new()
            .name("nrc-glhook-copy".into())
            .spawn(move || {
                for job in rx {
                    let started = Instant::now();
                    let len = job.width as usize * job.height as usize * 4;
                    let data = unsafe { std::slice::from_raw_parts(job.ptr as *const u8, len) };
                    if let Some(path) = &job.dump {
                        write_ppm(path, data, job.width as usize, job.height as usize, job.flipped);
                        log_line(&log_path, &format!("[nrc-glhook] dumped frame {} to {}", job.frame, path.display()));
                    }
                    if let Some(shm) = current(&worker_shm) {
                        if let Some(mut writer) = shm.begin_write(job.width, job.height, job.width * 4) {
                            writer.data().copy_from_slice(data);
                            writer.commit(job.frame, job.pts_ns, job.flipped);
                        }
                    }
                    job.busy.store(false, Ordering::Release);
                    worker_stats.copied.fetch_add(1, Ordering::Relaxed);
                    worker_stats.copy_ns.fetch_add(started.elapsed().as_nanos() as u64, Ordering::Relaxed);
                }
            })
            .ok()?;
        Some(Self { jobs, shm, stats })
    }
}

struct Stats {
    started: Instant,
    swaps: u64,
    issued: u64,
    dispatched: u64,
    dropped: u64,
    hook_total: Duration,
    hook_max: Duration,
}

impl Stats {
    fn new() -> Self {
        Self { started: Instant::now(), swaps: 0, issued: 0, dispatched: 0, dropped: 0, hook_total: Duration::ZERO, hook_max: Duration::ZERO }
    }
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
    dump_at: u64,
    dump_path: Option<PathBuf>,
    stats: Stats,
    log_path: PathBuf,
    shm_name: Option<String>,
    connected: bool,
    shm_retry_at: u64,
    surface_size: (i32, i32),
    size_checked_at: u64,
    target: (i32, i32),
    scaler: Option<Scaler>,
    worker: Worker,
}

enum Cell {
    Uninit,
    Disabled,
    Ready(Box<State>),
}

thread_local! {
    static STATE: RefCell<Cell> = const { RefCell::new(Cell::Uninit) };
}

fn runtime_dir() -> PathBuf {
    std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).unwrap_or_else(std::env::temp_dir)
}

fn log_line(path: &PathBuf, line: &str) {
    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(file, "{line}");
    }
}

pub fn on_swap(surface: Surface) {
    if std::env::var_os("NRC_GLHOOK_DISABLE").is_some() {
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
    let log_path = std::env::var_os("NRC_GLHOOK_LOG").map(PathBuf::from).unwrap_or_else(|| runtime_dir().join("nrc-glhook.log"));
    let gl = match Gl::load(api) {
        Ok(gl) => gl,
        Err(err) => {
            log_line(&log_path, &format!("[nrc-glhook] disabled: {err}"));
            return Cell::Disabled;
        }
    };
    let Some(worker) = Worker::spawn(log_path.clone()) else {
        log_line(&log_path, "[nrc-glhook] disabled: worker thread");
        return Cell::Disabled;
    };
    let persistent = gl.buffer_storage.is_some() && std::env::var_os("NRC_GLHOOK_NO_PERSISTENT").is_none();
    log_line(&log_path, &format!("[nrc-glhook] attached api={:?} pid={} persistent={persistent}", gl::name(api), std::process::id()));
    Cell::Ready(Box::new(State {
        api,
        gl,
        persistent,
        slots: Vec::new(),
        order: Vec::new(),
        width: 0,
        height: 0,
        frame: 0,
        dump_at: std::env::var("NRC_GLHOOK_DUMP_AT").ok().and_then(|v| v.parse().ok()).unwrap_or(300),
        dump_path: std::env::var_os("NRC_GLHOOK_DUMP").map(PathBuf::from),
        stats: Stats::new(),
        log_path,
        shm_name: std::env::var("NRC_CAPTURE_SHM")
            .ok()
            .filter(|v| !v.is_empty())
            .map(|v| v.replace("{pid}", &std::process::id().to_string())),
        connected: false,
        shm_retry_at: 0,
        surface_size: (0, 0),
        size_checked_at: 0,
        target: (0, 0),
        scaler: None,
        worker,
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
        if self.target.0 > 0 {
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
        if self.target.0 > 0 {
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

    fn connected(&self) -> bool {
        self.connected
    }

    fn wants_dump(&self) -> bool {
        self.dump_path.is_some()
    }

    fn set_shm(&self, shm: Option<Arc<FrameShm>>) {
        if let Ok(mut guard) = self.worker.shm.write() {
            *guard = shm;
        }
    }

    fn refresh_shm(&mut self) {
        if self.connected {
            if self.frame % SHM_RETRY_EVERY == 0 && !current(&self.worker.shm).is_some_and(|shm| shm.consumer_alive()) {
                self.connected = false;
                self.shm_retry_at = self.frame + SHM_RETRY_EVERY;
                self.target = (0, 0);
                self.set_shm(None);
                log_line(&self.log_path, "[nrc-glhook] consumer gone");
            }
            if self.frame % SIZE_CHECK_EVERY == 0 {
                self.refresh_target();
            }
            return;
        }
        let Some(name) = self.shm_name.clone() else { return };
        if self.frame < self.shm_retry_at {
            return;
        }
        self.shm_retry_at = self.frame + SHM_RETRY_EVERY;
        if let Ok(shm) = FrameShm::open(&name) {
            if shm.consumer_alive() {
                log_line(&self.log_path, &format!("[nrc-glhook] connected to {name} capacity={}", shm.slot_capacity()));
                self.set_shm(Some(Arc::new(shm)));
                self.connected = true;
                self.refresh_target();
            }
        }
    }

    fn refresh_target(&mut self) {
        let target = current(&self.worker.shm).map(|shm| shm.target_size()).unwrap_or((0, 0));
        let target = (target.0.min(8192) as i32 & !1, target.1.min(8192) as i32 & !1);
        let target = if target.0 > 0 && target.1 > 0 { target } else { (0, 0) };
        if target != self.target {
            log_line(&self.log_path, &format!("[nrc-glhook] output size {}x{}", target.0, target.1));
            self.target = target;
        }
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
            log_line(&self.log_path, &format!("[nrc-glhook] kept {leaked} buffers mapped because the copy thread still reads them"));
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
            log_line(&self.log_path, "[nrc-glhook] persistent mapping unavailable, using map fallback");
        }
        self.width = width;
        self.height = height;
        log_line(&self.log_path, &format!("[nrc-glhook] surface {width}x{height} persistent={}", self.persistent));
    }

    fn take_dump(&mut self, frame: u64) -> Option<PathBuf> {
        if frame < self.dump_at {
            return None;
        }
        self.dump_path.take()
    }

    unsafe fn dispatch(&mut self, index: usize) {
        let (width, height) = (self.width as u32, self.height as u32);
        let frame = self.slots[index].frame;
        let dump = self.take_dump(frame);
        if self.slots[index].mapped.is_null() {
            self.copy_inline(index, dump);
            return;
        }
        let slot = &self.slots[index];
        slot.busy.store(true, Ordering::Release);
        let job = Job { ptr: slot.mapped as usize, width, height, frame, pts_ns: slot.pts_ns, flipped: slot.flipped, dump, busy: slot.busy.clone() };
        match self.worker.jobs.try_send(job) {
            Ok(()) => self.stats.dispatched += 1,
            Err(TrySendError::Full(job)) | Err(TrySendError::Disconnected(job)) => {
                job.busy.store(false, Ordering::Release);
                self.stats.dropped += 1;
            }
        }
    }

    unsafe fn copy_inline(&mut self, index: usize, dump: Option<PathBuf>) {
        let gl = &self.gl;
        let slot = &self.slots[index];
        let bytes = self.width as isize * self.height as isize * 4;
        (gl.bind_buffer)(gl::PIXEL_PACK_BUFFER, slot.pbo);
        let ptr = (gl.map_buffer_range)(gl::PIXEL_PACK_BUFFER, 0, bytes, gl::MAP_READ_BIT);
        if ptr.is_null() {
            self.stats.dropped += 1;
            return;
        }
        let data = std::slice::from_raw_parts(ptr as *const u8, bytes as usize);
        if let Some(path) = dump {
            write_ppm(&path, data, self.width as usize, self.height as usize, slot.flipped);
        }
        if let Some(shm) = current(&self.worker.shm).filter(|_| self.connected) {
            if let Some(mut writer) = shm.begin_write(self.width as u32, self.height as u32, self.width as u32 * 4) {
                writer.data().copy_from_slice(data);
                writer.commit(slot.frame, slot.pts_ns, slot.flipped);
            }
        }
        (gl.unmap_buffer)(gl::PIXEL_PACK_BUFFER);
        self.stats.dispatched += 1;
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
        self.refresh_shm();
        if !self.connected() && !self.wants_dump() {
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
        let scaled = self.target.0 > 0;
        let (width, height) = if scaled { self.target } else { source };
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
                    self.stats.issued += 1;
                }
                None => self.stats.dropped += 1,
            }
        }
        self.restore(&saved);
        self.frame += 1;
        let elapsed = started.elapsed();
        self.stats.swaps += 1;
        self.stats.hook_total += elapsed;
        self.stats.hook_max = self.stats.hook_max.max(elapsed);
        self.report();
    }

    fn report(&mut self) {
        let window = self.stats.started.elapsed();
        if window < REPORT_EVERY {
            return;
        }
        let copied = self.worker.stats.copied.swap(0, Ordering::Relaxed);
        let copy_ns = self.worker.stats.copy_ns.swap(0, Ordering::Relaxed);
        let swaps = self.stats.swaps.max(1);
        log_line(
            &self.log_path,
            &format!(
                "[nrc-glhook] {:?} {}x{} fps={:.1} issued={} dispatched={} copied={} dropped={} hook_avg_us={} hook_max_us={} worker_copy_avg_us={}",
                self.api,
                self.width,
                self.height,
                self.stats.swaps as f64 / window.as_secs_f64(),
                self.stats.issued,
                self.stats.dispatched,
                copied,
                self.stats.dropped,
                self.stats.hook_total.as_micros() / swaps as u128,
                self.stats.hook_max.as_micros(),
                copy_ns / copied.max(1) / 1000,
            ),
        );
        self.stats = Stats::new();
    }
}

fn write_ppm(path: &PathBuf, bgra: &[u8], width: usize, height: usize, flipped: bool) {
    let mut out = Vec::with_capacity(width * height * 3 + 32);
    out.extend_from_slice(format!("P6\n{width} {height}\n255\n").as_bytes());
    for index in 0..height {
        let row = if flipped { height - 1 - index } else { index };
        let line = &bgra[row * width * 4..(row + 1) * width * 4];
        for px in line.chunks_exact(4) {
            out.extend_from_slice(&[px[2], px[1], px[0]]);
        }
    }
    let _ = std::fs::write(path, out);
}
