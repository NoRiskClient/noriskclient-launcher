use std::collections::HashMap;
use std::os::fd::{AsRawFd, OwnedFd};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use anyhow::{anyhow, Context, Result};
use ashpd::desktop::screencast::{CursorMode, Screencast, SourceType};
use ashpd::desktop::PersistMode;
use gstreamer as gst;
use gstreamer::glib::object::Cast as _;
use gstreamer::prelude::*;
use gstreamer_app as gst_app;
use norisk_frameshm::FrameInfo;
use norisk_ipc::ErrorCode;

pub type Failure = Arc<Mutex<Option<(ErrorCode, String)>>>;

#[derive(Debug)]
struct NotShared(String);

impl std::fmt::Display for NotShared {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for NotShared {}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Monitor,
    Window,
}

impl Kind {
    fn source(self) -> SourceType {
        match self {
            Kind::Monitor => SourceType::Monitor,
            Kind::Window => SourceType::Window,
        }
    }

    fn prefix(self) -> &'static str {
        match self {
            Kind::Monitor => "monitor",
            Kind::Window => "window",
        }
    }
}

#[derive(Default)]
struct Latest {
    sequence: u64,
    data: Vec<u8>,
    width: u32,
    height: u32,
    stride: u32,
    pts_ns: u64,
}

pub struct ScreenSource {
    latest: Arc<Mutex<Latest>>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl ScreenSource {
    pub fn start(kind: Kind, key: String, pid: Option<u32>, width: u32, height: u32, failure: Failure) -> Result<Self> {
        let latest = Arc::new(Mutex::new(Latest::default()));
        let stop = Arc::new(AtomicBool::new(false));
        let thread = {
            let (latest, stop) = (latest.clone(), stop.clone());
            std::thread::Builder::new().name("nrc-screencast".into()).spawn(move || {
                let outcome = if super::x11grab::session() {
                    super::x11grab::source(kind, &key, pid).and_then(|source| stream(&source, width, height, &latest, &stop))
                } else {
                    run(kind, &key, width, height, &latest, &stop)
                };
                if let Err(error) = outcome {
                    log::error!("Screen recording stopped: {error:#}");
                    let code = if error.is::<NotShared>() { ErrorCode::ScreenNotShared } else { ErrorCode::EncoderUnavailable };
                    *failure.lock().unwrap_or_else(|e| e.into_inner()) = Some((code, format!("{error:#}")));
                }
            })?
        };
        Ok(Self { latest, stop, thread: Some(thread) })
    }

    pub fn read_latest(&self, after: u64, out: &mut Vec<u8>) -> Option<FrameInfo> {
        let latest = self.latest.lock().unwrap_or_else(|e| e.into_inner());
        if latest.sequence <= after || latest.data.is_empty() {
            return None;
        }
        out.clear();
        out.extend_from_slice(&latest.data);
        Some(FrameInfo {
            sequence: latest.sequence,
            frame: latest.sequence,
            width: latest.width,
            height: latest.height,
            stride: latest.stride,
            format: 0,
            flipped: false,
            pts_ns: latest.pts_ns,
        })
    }
}

impl Drop for ScreenSource {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

struct Cast {
    fd: OwnedFd,
    node: u32,
}

fn runtime() -> Result<&'static tokio::runtime::Runtime> {
    static RUNTIME: OnceLock<tokio::runtime::Runtime> = OnceLock::new();
    if let Some(runtime) = RUNTIME.get() {
        return Ok(runtime);
    }
    let built = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .thread_name("nrc-portal")
        .enable_all()
        .build()?;
    Ok(RUNTIME.get_or_init(|| built))
}

async fn stopped(stop: &AtomicBool) {
    while !stop.load(Ordering::Relaxed) {
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

fn run(kind: Kind, key: &str, width: u32, height: u32, latest: &Arc<Mutex<Latest>>, stop: &AtomicBool) -> Result<()> {
    let token_key = format!("{}:{key}", kind.prefix());
    let mut attempts = 0;
    loop {
        let started = Instant::now();
        let outcome = share(kind, &token_key, width, height, latest, stop);
        let Err(error) = outcome else { return Ok(()) };
        if started.elapsed() > Duration::from_secs(60) {
            attempts = 0;
        }
        let remembered = load_tokens().contains_key(&token_key);
        if stop.load(Ordering::Relaxed) || error.is::<NotShared>() || !remembered || attempts >= 3 {
            return Err(error);
        }
        attempts += 1;
        log::warn!("The shared {} ended ({error:#}), so it is asked for again", kind.prefix());
        std::thread::sleep(Duration::from_secs(1));
    }
}

fn share(
    kind: Kind,
    token_key: &str,
    width: u32,
    height: u32,
    latest: &Arc<Mutex<Latest>>,
    stop: &AtomicBool,
) -> Result<()> {
    let runtime = runtime()?;
    let (proxy, session) = runtime.block_on(async {
        if let Ok(app) = norisk_ipc::LINUX_APP_ID.parse::<ashpd::AppID>() {
            if let Err(error) = ashpd::register_host_app(app).await {
                log::debug!("Could not register with the desktop portal: {error}");
            }
        }
        let proxy = Screencast::new().await.context("this desktop offers no screen recording portal")?;
        let session = proxy.create_session().await?;
        Ok::<_, anyhow::Error>((proxy, session))
    })?;

    let shared = runtime.block_on(async {
        let handshake = async {
            let cursor = match proxy.available_cursor_modes().await {
                Ok(modes) if modes.contains(CursorMode::Embedded) => CursorMode::Embedded,
                _ => CursorMode::Hidden,
            };
            let token = load_tokens().remove(token_key);
            log::info!(
                "Asking the desktop to share a {} ({})",
                kind.prefix(),
                if token.is_some() { "remembered choice" } else { "the user picks it" }
            );
            proxy
                .select_sources(&session, cursor, kind.source().into(), false, token.as_deref(), PersistMode::ExplicitlyRevoked)
                .await?;
            let response = proxy
                .start(&session, None)
                .await?
                .response()
                .map_err(|error| anyhow!("the screen was not shared: {error}"))?;
            let stream = response.streams().first().ok_or_else(|| anyhow!("the desktop shared no stream"))?;
            log::info!(
                "The desktop shared a {:?} at {:?} sized {:?}",
                stream.source_type(),
                stream.position(),
                stream.size()
            );
            if stream.source_type() == Some(SourceType::Virtual) {
                forget_token(token_key);
                return Err(anyhow!("the desktop shared a new virtual screen, which shows nothing, so pick a real screen instead"));
            }
            if let Some(token) = response.restore_token() {
                save_token(token_key, token);
            }
            let fd = proxy.open_pipe_wire_remote(&session).await?;
            log::info!("Sharing PipeWire node {} at {:?}", stream.pipe_wire_node_id(), stream.size());
            Ok::<_, anyhow::Error>(Cast { fd, node: stream.pipe_wire_node_id() })
        };
        tokio::select! {
            cast = handshake => cast.map(Some),
            () = stopped(stop) => Ok(None),
        }
    });

    let result = match shared {
        Ok(Some(cast)) => match cast.fd.try_clone() {
            Ok(fd) => stream(
                &format!(
                    "pipewiresrc name=source fd={} path={} do-timestamp=true keepalive-time=1000 always-copy=true",
                    fd.as_raw_fd(),
                    cast.node
                ),
                width,
                height,
                latest,
                stop,
            ),
            Err(error) => Err(error.into()),
        },
        Ok(None) => {
            log::info!("Stopped waiting for the desktop to share a {}", kind.prefix());
            Ok(())
        }
        Err(error) => Err(anyhow::Error::new(NotShared(format!("{error:#}")))),
    };
    runtime.block_on(async {
        let _ = session.close().await;
        drop(proxy);
    });
    result
}

fn stream(source: &str, width: u32, height: u32, latest: &Arc<Mutex<Latest>>, stop: &AtomicBool) -> Result<()> {
    gst::init().context("GStreamer could not start")?;
    let description = format!(
        "{source} \
         ! videoconvert ! video/x-raw,format=BGRA \
         ! capssetter caps=\"video/x-raw,pixel-aspect-ratio=(fraction)1/1\" \
         ! videoscale add-borders=true \
         ! video/x-raw,format=BGRA,width={width},height={height},pixel-aspect-ratio=1/1 \
         ! appsink name=frames max-buffers=1 drop=true sync=false"
    );
    let pipeline = gst::parse_launch(&description)
        .context("a GStreamer plugin for screen recording is missing")?
        .downcast::<gst::Pipeline>()
        .map_err(|_| anyhow!("unexpected GStreamer pipeline"))?;
    let sink = pipeline
        .by_name("frames")
        .and_then(|element| element.downcast::<gst_app::AppSink>().ok())
        .ok_or_else(|| anyhow!("no frame sink in the pipeline"))?;

    let target = latest.clone();
    let source = pipeline.by_name("source").and_then(|element| element.static_pad("src"));
    let described = AtomicBool::new(false);
    sink.set_callbacks(
        gst_app::AppSinkCallbacks::builder()
            .new_sample(move |sink| {
                let sample = sink.pull_sample().map_err(|_| gst::FlowError::Eos)?;
                if !described.swap(true, Ordering::Relaxed) {
                    let caps = source.as_ref().and_then(|pad| pad.current_caps());
                    log::info!("The shared stream arrives as {}", caps.map_or_else(|| "unknown".into(), |c| c.to_string()));
                }
                let buffer = sample.buffer().ok_or(gst::FlowError::Error)?;
                let map = buffer.map_readable().map_err(|_| gst::FlowError::Error)?;
                let mut latest = target.lock().unwrap_or_else(|e| e.into_inner());
                latest.data.clear();
                latest.data.extend_from_slice(map.as_slice());
                latest.width = width;
                latest.height = height;
                latest.stride = (map.len() / height.max(1) as usize) as u32;
                latest.pts_ns = norisk_frameshm::monotonic_ns();
                latest.sequence += 1;
                Ok(gst::FlowSuccess::Ok)
            })
            .build(),
    );

    pipeline.set_state(gst::State::Playing).context("the screen stream would not start")?;
    let bus = pipeline.bus().ok_or_else(|| anyhow!("no GStreamer bus"))?;
    let outcome = loop {
        if stop.load(Ordering::Relaxed) {
            break Ok(());
        }
        let Some(message) = bus.timed_pop(gst::ClockTime::from_mseconds(200)) else {
            continue;
        };
        match message.view() {
            gst::MessageView::Error(error) => {
                break Err(anyhow!("{} ({})", error.error(), error.debug().unwrap_or_default()));
            }
            gst::MessageView::Eos(_) => break Err(anyhow!("the desktop stopped sharing the screen")),
            _ => {}
        }
    };
    let _ = pipeline.set_state(gst::State::Null);
    std::thread::sleep(Duration::from_millis(50));
    outcome
}

fn tokens_path() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/state")))?;
    Some(base.join("norisk-capture").join("screencast-tokens.json"))
}

fn load_tokens() -> HashMap<String, String> {
    tokens_path()
        .and_then(|path| std::fs::read(path).ok())
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

fn forget_token(key: &str) {
    let Some(path) = tokens_path() else {
        return;
    };
    let mut tokens = load_tokens();
    if tokens.remove(key).is_some() {
        if let Err(error) = std::fs::write(&path, serde_json::to_vec_pretty(&tokens).unwrap_or_default()) {
            log::warn!("Could not forget the shared screen: {error}");
        }
    }
}

fn save_token(key: &str, token: &str) {
    let Some(path) = tokens_path() else {
        return;
    };
    let mut tokens = load_tokens();
    tokens.insert(key.to_string(), token.to_string());
    let written = path
        .parent()
        .map_or(Ok(()), std::fs::create_dir_all)
        .and_then(|()| std::fs::write(&path, serde_json::to_vec_pretty(&tokens).unwrap_or_default()));
    if let Err(error) = written {
        log::warn!("Could not remember the shared screen: {error}");
    }
}

pub fn is_hooked(pid: u32) -> bool {
    let deadline = std::time::Instant::now() + Duration::from_secs(3);
    loop {
        if carries_hook(pid) {
            return true;
        }
        if std::time::Instant::now() >= deadline || !still_starting(pid) {
            return false;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

fn still_starting(pid: u32) -> bool {
    let parent_exe = std::fs::read_link(format!("/proc/{}/exe", std::os::unix::process::parent_id()));
    let exe = std::fs::read_link(format!("/proc/{pid}/exe"));
    matches!((exe, parent_exe), (Ok(exe), Ok(parent)) if exe == parent) || age(pid).is_some_and(|age| age < Duration::from_secs(2))
}

fn age(pid: u32) -> Option<Duration> {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    let started_ticks: u64 = stat.rsplit_once(')')?.1.split_whitespace().nth(19)?.parse().ok()?;
    let uptime: f64 = std::fs::read_to_string("/proc/uptime").ok()?.split_whitespace().next()?.parse().ok()?;
    let ticks = unsafe { libc::sysconf(libc::_SC_CLK_TCK) }.max(1) as f64;
    Some(Duration::from_secs_f64((uptime - started_ticks as f64 / ticks).max(0.0)))
}

fn carries_hook(pid: u32) -> bool {
    std::fs::read(format!("/proc/{pid}/environ"))
        .map(|environ| {
            environ
                .split(|&byte| byte == 0)
                .any(|entry| entry.starts_with(b"LD_PRELOAD=") && entry.windows(15).any(|w| w == b"norisk_glhook.s"))
        })
        .unwrap_or(false)
}

pub fn executable_of(pid: u32) -> String {
    std::fs::read_link(format!("/proc/{pid}/exe"))
        .ok()
        .and_then(|path| path.file_name().map(|name| name.to_string_lossy().into_owned()))
        .unwrap_or_else(|| pid.to_string())
}
