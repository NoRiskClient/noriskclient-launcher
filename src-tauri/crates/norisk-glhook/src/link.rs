use std::fs::OpenOptions;
use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{sync_channel, SyncSender, TrySendError};
use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant};

use norisk_frameshm::FrameShm;

pub const SLOTS: usize = 4;
pub const SIZE_CHECK_EVERY: u64 = 30;
const REPORT_EVERY: Duration = Duration::from_secs(5);
const SHM_RETRY_EVERY: u64 = 120;

pub struct Job {
    pub ptr: usize,
    pub width: u32,
    pub height: u32,
    pub frame: u64,
    pub pts_ns: u64,
    pub flipped: bool,
    pub busy: Arc<AtomicBool>,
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
    jobs: SyncSender<(Job, Option<PathBuf>)>,
    shm: SharedShm,
    stats: Arc<WorkerStats>,
}

impl Worker {
    fn spawn(log_path: PathBuf) -> Option<Self> {
        let (jobs, rx) = sync_channel::<(Job, Option<PathBuf>)>(SLOTS);
        let shm: SharedShm = Arc::new(RwLock::new(None));
        let stats = Arc::new(WorkerStats::default());
        let worker_shm = shm.clone();
        let worker_stats = stats.clone();
        std::thread::Builder::new()
            .name("nrc-glhook-copy".into())
            .spawn(move || {
                for (job, dump) in rx {
                    let started = Instant::now();
                    let len = job.width as usize * job.height as usize * 4;
                    let data = unsafe { std::slice::from_raw_parts(job.ptr as *const u8, len) };
                    if let Some(path) = &dump {
                        write_ppm(path, data, job.width as usize, job.height as usize, job.flipped);
                        log_line(&log_path, &format!("[nrc-glhook] dumped frame {} to {}", job.frame, path.display()));
                    }
                    if let Some(shm) = current(&worker_shm) {
                        write_frame(&shm, data, job.width, job.height, job.frame, job.pts_ns, job.flipped);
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

pub struct Link {
    log_path: PathBuf,
    shm_name: Option<String>,
    connected: bool,
    shm_retry_at: u64,
    target: (i32, i32),
    dump_at: u64,
    dump_path: Option<PathBuf>,
    stats: Stats,
    worker: Worker,
}

impl Link {
    pub fn new(log_path: PathBuf) -> Option<Self> {
        let worker = Worker::spawn(log_path.clone())?;
        Some(Self {
            log_path,
            shm_name: std::env::var("NRC_CAPTURE_SHM")
                .ok()
                .filter(|v| !v.is_empty())
                .map(|v| v.replace("{pid}", &std::process::id().to_string())),
            connected: false,
            shm_retry_at: 0,
            target: (0, 0),
            dump_at: std::env::var("NRC_GLHOOK_DUMP_AT").ok().and_then(|v| v.parse().ok()).unwrap_or(300),
            dump_path: std::env::var_os("NRC_GLHOOK_DUMP").map(PathBuf::from),
            stats: Stats::new(),
            worker,
        })
    }

    pub fn log(&self, line: &str) {
        log_line(&self.log_path, &format!("[nrc-glhook] {line}"));
    }

    pub fn wants_frames(&self) -> bool {
        self.connected || self.dump_path.is_some()
    }

    pub fn target(&self) -> (i32, i32) {
        self.target
    }

    fn set_shm(&self, shm: Option<Arc<FrameShm>>) {
        if let Ok(mut guard) = self.worker.shm.write() {
            *guard = shm;
        }
    }

    pub fn refresh(&mut self, frame: u64) {
        if self.connected {
            if frame % SHM_RETRY_EVERY == 0 && !current(&self.worker.shm).is_some_and(|shm| shm.consumer_alive()) {
                self.connected = false;
                self.shm_retry_at = frame + SHM_RETRY_EVERY;
                self.target = (0, 0);
                self.set_shm(None);
                self.log("consumer gone");
            }
            if frame % SIZE_CHECK_EVERY == 0 {
                self.refresh_target();
            }
            return;
        }
        let Some(name) = self.shm_name.clone() else { return };
        if frame < self.shm_retry_at {
            return;
        }
        self.shm_retry_at = frame + SHM_RETRY_EVERY;
        if let Ok(shm) = FrameShm::open(&name) {
            if shm.consumer_alive() {
                self.log(&format!("connected to {name} capacity={}", shm.slot_capacity()));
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
            self.log(&format!("output size {}x{}", target.0, target.1));
            self.target = target;
        }
    }

    fn take_dump(&mut self, frame: u64) -> Option<PathBuf> {
        if frame < self.dump_at {
            return None;
        }
        self.dump_path.take()
    }

    pub fn dispatch(&mut self, job: Job) {
        let dump = self.take_dump(job.frame);
        job.busy.store(true, Ordering::Release);
        match self.worker.jobs.try_send((job, dump)) {
            Ok(()) => self.stats.dispatched += 1,
            Err(TrySendError::Full((job, _))) | Err(TrySendError::Disconnected((job, _))) => {
                job.busy.store(false, Ordering::Release);
                self.stats.dropped += 1;
            }
        }
    }

    pub fn write_now(&mut self, data: &[u8], width: u32, height: u32, frame: u64, pts_ns: u64, flipped: bool) {
        if let Some(path) = self.take_dump(frame) {
            write_ppm(&path, data, width as usize, height as usize, flipped);
        }
        if let Some(shm) = current(&self.worker.shm).filter(|_| self.connected) {
            write_frame(&shm, data, width, height, frame, pts_ns, flipped);
        }
        self.stats.dispatched += 1;
    }

    pub fn issued(&mut self) {
        self.stats.issued += 1;
    }

    pub fn dropped(&mut self) {
        self.stats.dropped += 1;
    }

    pub fn finish_frame(&mut self, spent: Duration, api: &str, width: i32, height: i32) {
        self.stats.swaps += 1;
        self.stats.hook_total += spent;
        self.stats.hook_max = self.stats.hook_max.max(spent);
        let window = self.stats.started.elapsed();
        if window < REPORT_EVERY {
            return;
        }
        let copied = self.worker.stats.copied.swap(0, Ordering::Relaxed);
        let copy_ns = self.worker.stats.copy_ns.swap(0, Ordering::Relaxed);
        self.log(&format!(
            "{api} {width}x{height} fps={:.1} issued={} dispatched={} copied={copied} dropped={} hook_avg_us={} hook_max_us={} worker_copy_avg_us={}",
            self.stats.swaps as f64 / window.as_secs_f64(),
            self.stats.issued,
            self.stats.dispatched,
            self.stats.dropped,
            self.stats.hook_total.as_micros() / self.stats.swaps as u128,
            self.stats.hook_max.as_micros(),
            copy_ns / copied.max(1) / 1000,
        ));
        self.stats = Stats::new();
    }
}

pub fn disabled() -> bool {
    std::env::var_os("NRC_GLHOOK_DISABLE").is_some()
}

pub fn log_path() -> PathBuf {
    std::env::var_os("NRC_GLHOOK_LOG").map(PathBuf::from).unwrap_or_else(|| {
        std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).unwrap_or_else(std::env::temp_dir).join("nrc-glhook.log")
    })
}

pub fn log_line(path: &PathBuf, line: &str) {
    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(file, "{line}");
    }
}

fn write_frame(shm: &FrameShm, data: &[u8], width: u32, height: u32, frame: u64, pts_ns: u64, flipped: bool) {
    if let Some(mut writer) = shm.begin_write(width, height, width * 4) {
        writer.data().copy_from_slice(data);
        writer.commit(frame, pts_ns, flipped);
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
