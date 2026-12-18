use std::sync::atomic::{AtomicI64, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use windows::core::{IInspectable, Interface};
use windows::Foundation::{EventRegistrationToken, TimeSpan, TypedEventHandler};
use windows::Graphics::Capture::{
    Direct3D11CaptureFrame, Direct3D11CaptureFramePool, GraphicsCaptureItem, GraphicsCaptureSession,
};
use windows::Graphics::DirectX::DirectXPixelFormat;
use windows::Graphics::SizeInt32;
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Direct3D11::ID3D11Texture2D;
use windows::Win32::System::WinRT::Direct3D11::IDirect3DDxgiInterfaceAccess;
use windows::Win32::System::WinRT::Graphics::Capture::IGraphicsCaptureItemInterop;

use super::device::CaptureDevice;
use super::window::{self, WindowState};

const FRAME_POOL_SIZE: i32 = 3;

pub struct BgraFrame<'a> {
    pub texture: &'a ID3D11Texture2D,
    pub width: u32,
    pub height: u32,
    pub timestamp_100ns: i64,
}

pub struct HeldFrame {
    frame: Direct3D11CaptureFrame,
    pub texture: ID3D11Texture2D,
    pub width: u32,
    pub height: u32,
    timestamp_100ns: i64,
}

unsafe impl Send for HeldFrame {}
unsafe impl Sync for HeldFrame {}

impl HeldFrame {
    fn as_bgra(&self) -> BgraFrame<'_> {
        BgraFrame {
            texture: &self.texture,
            width: self.width,
            height: self.height,
            timestamp_100ns: self.timestamp_100ns,
        }
    }
}

impl Drop for HeldFrame {
    fn drop(&mut self) {
        let _ = self.frame.Close();
    }
}

pub trait FrameSink: Send + Sync + 'static {
    fn on_frame(&self, frame: BgraFrame<'_>);
}

impl<F> FrameSink for F
where
    F: Fn(BgraFrame<'_>) + Send + Sync + 'static,
{
    fn on_frame(&self, frame: BgraFrame<'_>) {
        self(frame)
    }
}

#[derive(Debug, Default, Clone, Copy)]
pub struct CaptureStats {
    pub received: u64,
    pub delivered: u64,
    pub gated: u64,
    pub size_changes: u64,
}

struct Inner {
    device: CaptureDevice,
    sink: Box<dyn Fn(HeldFrame) + Send + Sync>,
    min_interval_100ns: i64,
    last_delivered_100ns: AtomicI64,
    last_frame_nanos: AtomicU64,
    started: Instant,
    received: AtomicU64,
    delivered: AtomicU64,
    gated: AtomicU64,
    size_changes: AtomicU64,
    current_size: Mutex<SizeInt32>,
}

unsafe impl Send for Inner {}
unsafe impl Sync for Inner {}

#[derive(Clone, Copy)]
pub enum Source {
    Window(HWND),
    Screen(windows::Win32::Graphics::Gdi::HMONITOR),
}

pub fn is_supported() -> bool {
    GraphicsCaptureSession::IsSupported().unwrap_or(false)
}

pub struct CaptureSession {
    hwnd: Option<HWND>,
    inner: Arc<Inner>,
    pool: Direct3D11CaptureFramePool,
    session: GraphicsCaptureSession,
    frame_arrived: EventRegistrationToken,
    pub border_disabled: bool,
}

impl CaptureSession {
    pub fn start(
        device: CaptureDevice,
        source: Source,
        target_fps: u32,
        border: bool,
        sink: impl FrameSink,
    ) -> Result<Self> {
        let sink = move |frame: HeldFrame| sink.on_frame(frame.as_bgra());
        Self::open(device, source, target_fps, border, Box::new(sink))
    }

    pub fn start_holding(
        device: CaptureDevice,
        source: Source,
        update_every: Duration,
        border: bool,
        sink: impl Fn(HeldFrame) + Send + Sync + 'static,
    ) -> Result<Self> {
        let capture = Self::open(device, source, 0, border, Box::new(sink))?;
        let every = TimeSpan {
            Duration: (update_every.as_nanos() / 100) as i64,
        };
        if let Err(e) = capture.session.SetMinUpdateInterval(every) {
            log::debug!("This Windows picks the capture rate itself: {e}");
        }
        Ok(capture)
    }

    fn open(
        device: CaptureDevice,
        source: Source,
        target_fps: u32,
        border: bool,
        sink: Box<dyn Fn(HeldFrame) + Send + Sync>,
    ) -> Result<Self> {
        let interop: IGraphicsCaptureItemInterop =
            windows::core::factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()
                .context("GraphicsCaptureItem interop factory unavailable")?;
        let (item, hwnd): (GraphicsCaptureItem, Option<HWND>) = unsafe {
            match source {
                Source::Window(hwnd) => (
                    interop.CreateForWindow(hwnd).context("CreateForWindow failed")?,
                    Some(hwnd),
                ),
                Source::Screen(monitor) => (
                    interop.CreateForMonitor(monitor).context("CreateForMonitor failed")?,
                    None,
                ),
            }
        };

        let size = item.Size().context("capture item has no size")?;

        let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(
            &device.winrt_device,
            DirectXPixelFormat::B8G8R8A8UIntNormalized,
            FRAME_POOL_SIZE,
            size,
        )
        .context("CreateFreeThreaded frame pool failed")?;

        let inner = Arc::new(Inner {
            device,
            sink,
            min_interval_100ns: if target_fps == 0 {
                0
            } else {
                (10_000_000 / target_fps as i64) * 9 / 10
            },
            last_delivered_100ns: AtomicI64::new(i64::MIN),
            last_frame_nanos: AtomicU64::new(0),
            started: Instant::now(),
            received: AtomicU64::new(0),
            delivered: AtomicU64::new(0),
            gated: AtomicU64::new(0),
            size_changes: AtomicU64::new(0),
            current_size: Mutex::new(size),
        });

        let handler_inner = Arc::clone(&inner);
        let frame_arrived = pool
            .FrameArrived(&TypedEventHandler::<
                Direct3D11CaptureFramePool,
                IInspectable,
            >::new(move |sender, _| {
                if let Some(pool) = sender.as_ref() {
                    handler_inner.on_frame_arrived(pool);
                }
                Ok(())
            }))
            .context("subscribing to FrameArrived failed")?;

        let session = pool
            .CreateCaptureSession(&item)
            .context("CreateCaptureSession failed")?;

        let border_disabled = !border && session.SetIsBorderRequired(false).is_ok();

        session.StartCapture().context("StartCapture failed")?;

        log::info!(
            "Capture started: {}x{} @ target {} fps, border {}",
            size.Width,
            size.Height,
            target_fps,
            if border_disabled { "hidden" } else { "forced by OS" }
        );

        Ok(Self {
            hwnd,
            inner,
            pool,
            session,
            frame_arrived,
            border_disabled,
        })
    }

    pub fn stats(&self) -> CaptureStats {
        CaptureStats {
            received: self.inner.received.load(Ordering::Relaxed),
            delivered: self.inner.delivered.load(Ordering::Relaxed),
            gated: self.inner.gated.load(Ordering::Relaxed),
            size_changes: self.inner.size_changes.load(Ordering::Relaxed),
        }
    }

    pub fn window_state(&self) -> WindowState {
        match self.hwnd {
            Some(hwnd) => window::state_of(hwnd),
            None => WindowState {
                alive: true,
                minimized: false,
                foreground: true,
            },
        }
    }

    pub fn window_pid(&self) -> u32 {
        self.hwnd.map_or(0, window::pid_of)
    }

    pub fn is_screen(&self) -> bool {
        self.hwnd.is_none()
    }

    pub fn since_last_frame(&self) -> Duration {
        let nanos = self.inner.last_frame_nanos.load(Ordering::Relaxed);
        let elapsed = self.inner.started.elapsed();
        if nanos == 0 {
            return elapsed;
        }
        elapsed.saturating_sub(Duration::from_nanos(nanos))
    }

    pub fn adapter(&self) -> &str {
        &self.inner.device.adapter_name
    }
}

impl Drop for CaptureSession {
    fn drop(&mut self) {
        let _ = self.session.Close();
        let _ = self.pool.RemoveFrameArrived(self.frame_arrived);
        let _ = self.pool.Close();
    }
}

impl Inner {
    fn on_frame_arrived(&self, pool: &Direct3D11CaptureFramePool) {
        let frame = match pool.TryGetNextFrame() {
            Ok(frame) => frame,
            Err(e) if e.code().is_ok() => return,
            Err(e) => {
                log::warn!("TryGetNextFrame failed: {e}");
                return;
            }
        };

        self.received.fetch_add(1, Ordering::Relaxed);

        if let Err(e) = self.handle(pool, frame) {
            log::warn!("Dropping frame: {e:#}");
        }
    }

    fn handle(
        &self,
        pool: &Direct3D11CaptureFramePool,
        frame: Direct3D11CaptureFrame,
    ) -> Result<()> {
        let content = frame.ContentSize().context("frame has no content size")?;

        {
            let mut current = self
                .current_size
                .lock()
                .unwrap_or_else(|poison| poison.into_inner());
            if content.Width != current.Width || content.Height != current.Height {
                log::info!(
                    "Window resized {}x{} -> {}x{}, recreating frame pool",
                    current.Width,
                    current.Height,
                    content.Width,
                    content.Height
                );
                pool.Recreate(
                    &self.device.winrt_device,
                    DirectXPixelFormat::B8G8R8A8UIntNormalized,
                    FRAME_POOL_SIZE,
                    content,
                )
                .context("frame pool Recreate failed")?;
                *current = content;
                self.size_changes.fetch_add(1, Ordering::Relaxed);
            }
        }

        let timestamp = frame
            .SystemRelativeTime()
            .context("frame has no timestamp")?
            .Duration;

        let last = self.last_delivered_100ns.load(Ordering::Relaxed);
        if last != i64::MIN && timestamp.saturating_sub(last) < self.min_interval_100ns {
            self.gated.fetch_add(1, Ordering::Relaxed);
            let _ = frame.Close();
            return Ok(());
        }
        self.last_delivered_100ns.store(timestamp, Ordering::Relaxed);
        self.last_frame_nanos.store(
            self.started.elapsed().as_nanos() as u64,
            Ordering::Relaxed,
        );

        let surface = frame.Surface().context("frame has no surface")?;
        let access: IDirect3DDxgiInterfaceAccess = surface
            .cast()
            .context("surface does not expose IDirect3DDxgiInterfaceAccess")?;
        let texture: ID3D11Texture2D =
            unsafe { access.GetInterface() }.context("surface is not an ID3D11Texture2D")?;

        (self.sink)(HeldFrame {
            frame,
            texture,
            width: content.Width.max(0) as u32,
            height: content.Height.max(0) as u32,
            timestamp_100ns: timestamp,
        });
        self.delivered.fetch_add(1, Ordering::Relaxed);

        Ok(())
    }
}
