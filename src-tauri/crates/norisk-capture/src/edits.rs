use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, TryLockError};
use std::time::{Duration, Instant};

use norisk_ipc::{CaptureError, CaptureToLauncher, ErrorCode};

pub type Emit = Arc<dyn Fn(CaptureToLauncher) + Send + Sync>;

const PROGRESS_EVERY: Duration = Duration::from_millis(150);

const TURN_CHECK: Duration = Duration::from_millis(50);

static ONE_EDIT_AT_A_TIME: Mutex<()> = Mutex::new(());

static JOBS: Mutex<Option<HashMap<PathBuf, Arc<AtomicBool>>>> = Mutex::new(None);

#[derive(Debug)]
pub struct Cancelled;

impl std::fmt::Display for Cancelled {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("the export was cancelled")
    }
}

impl std::error::Error for Cancelled {}

struct Job {
    destination: PathBuf,
    stopped: Arc<AtomicBool>,
}

impl Job {
    fn enlist(destination: PathBuf) -> Self {
        let stopped = Arc::new(AtomicBool::new(false));
        jobs()
            .get_or_insert_default()
            .insert(destination.clone(), stopped.clone());
        Self { destination, stopped }
    }

    fn check(&self) -> anyhow::Result<()> {
        if self.stopped.load(Ordering::Relaxed) {
            return Err(Cancelled.into());
        }
        Ok(())
    }

    fn turn(&self) -> anyhow::Result<MutexGuard<'static, ()>> {
        loop {
            self.check()?;
            match ONE_EDIT_AT_A_TIME.try_lock() {
                Ok(turn) => return Ok(turn),
                Err(TryLockError::Poisoned(e)) => return Ok(e.into_inner()),
                Err(TryLockError::WouldBlock) => std::thread::sleep(TURN_CHECK),
            }
        }
    }
}

impl Drop for Job {
    fn drop(&mut self) {
        if let Some(jobs) = jobs().as_mut() {
            jobs.remove(&self.destination);
        }
    }
}

fn jobs() -> MutexGuard<'static, Option<HashMap<PathBuf, Arc<AtomicBool>>>> {
    JOBS.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn cancel(destination: &Path) {
    match jobs().as_ref().and_then(|jobs| jobs.get(destination)) {
        Some(stopped) => {
            log::info!("Cancelling the export to {}", destination.display());
            stopped.store(true, Ordering::Relaxed);
        }
        None => log::debug!("No export to {} is running any more", destination.display()),
    }
}

pub fn prepare_preview(emit: Emit, request: norisk_ipc::AudioPreviewRequest) {
    let events = emit;

    let spawned = std::thread::Builder::new()
        .name("nrc-preview".into())
        .spawn(
            move || match crate::preview::prepare(&request.source, request.waveform_only) {
                Ok(tracks) => {
                    events(CaptureToLauncher::AudioPreviewReady(
                        norisk_ipc::AudioPreview {
                            source: request.source,
                            tracks,
                        },
                    ));
                }
                Err(e) => {
                    log::warn!("Could not prepare the audio preview: {e:#}");
                    events(CaptureToLauncher::AudioPreviewReady(
                        norisk_ipc::AudioPreview {
                            source: request.source,
                            tracks: Vec::new(),
                        },
                    ));
                }
            },
        );

    if let Err(e) = spawned {
        log::warn!("Could not start the audio preview: {e}");
    }
}

pub fn export_vertical(emit: Emit, request: norisk_ipc::ExportVerticalRequest) {
    spawn_export(
        emit,
        "nrc-export",
        "Vertical export failed",
        "could not start the export",
        request.source.clone(),
        request.destination.clone(),
        move |report| {
            let started = Instant::now();
            let result = crate::render::render(&request, report)?;
            log::info!(
                "Exported {} as {}x{} in {} ms",
                request.source.display(),
                result.width,
                result.height,
                started.elapsed().as_millis()
            );
            Ok(CaptureToLauncher::ClipExported(norisk_ipc::ExportedClip {
                path: result.path,
                source: request.source,
                width: result.width,
                height: result.height,
                duration_seconds: result.duration_seconds,
                size_bytes: result.size_bytes,
            }))
        },
    );
}

pub fn export_gif(emit: Emit, request: norisk_ipc::ExportGifRequest) {
    spawn_export(
        emit,
        "nrc-gif",
        "GIF export failed",
        "could not start the GIF export",
        request.source.clone(),
        request.destination.clone(),
        move |report| {
            let started = Instant::now();
            let result = match request.edit {
                Some(edit) => crate::gif::to_edited_gif(*edit, &request.destination, report)?,
                None => crate::gif::to_gif(&request.source, &request.destination, report)?,
            };
            log::info!(
                "Turned {} into a GIF in {} ms",
                request.source.display(),
                started.elapsed().as_millis()
            );
            Ok(CaptureToLauncher::GifExported(norisk_ipc::ExportedGif {
                path: result.path,
                source: request.source,
                width: result.width,
                height: result.height,
                frames: result.frames,
                duration_seconds: result.duration_seconds,
                size_bytes: result.size_bytes,
                truncated: result.truncated,
            }))
        },
    );
}

fn spawn_export<F>(
    emit: Emit,
    thread: &str,
    failed: &'static str,
    unstarted: &str,
    source: PathBuf,
    destination: PathBuf,
    work: F,
) where
    F: FnOnce(&dyn Fn(u32, u32) -> anyhow::Result<()>) -> anyhow::Result<CaptureToLauncher>
        + Send
        + 'static,
{
    let events = emit.clone();
    let about = (source.clone(), destination.clone());
    let target = destination.clone();
    let job = Job::enlist(destination.clone());

    let spawned = std::thread::Builder::new()
        .name(thread.into())
        .spawn(move || {
            let last = std::cell::Cell::new(None::<Instant>);
            let report = |done: u32, total: u32| {
                job.check()?;
                let finished = done >= total;
                if !finished && last.get().is_some_and(|at| at.elapsed() < PROGRESS_EVERY) {
                    return Ok(());
                }
                last.set(Some(Instant::now()));
                events(CaptureToLauncher::ExportProgress(
                    norisk_ipc::ExportProgress {
                        source: source.clone(),
                        destination: Some(target.clone()),
                        done,
                        total,
                    },
                ));
                Ok(())
            };

            match job.turn().and_then(|_turn| work(&report)) {
                Ok(exported) => {
                    events(exported);
                }
                Err(e) if e.is::<Cancelled>() => {
                    log::info!("Stopped writing {}", destination.display());
                    events(CaptureToLauncher::ExportCancelled(norisk_ipc::CancelledExport {
                        source: source.clone(),
                        destination,
                    }));
                }
                Err(e) => {
                    log::error!("{failed}: {e:#}");
                    let code = if e.is::<crate::render::TooLarge>() {
                        ErrorCode::ClipTooLarge
                    } else if e.is::<crate::music::MediaFault>() {
                        ErrorCode::MediaUnreadable
                    } else {
                        ErrorCode::ClipWrite
                    };
                    events(edit_failed(code, format!("{e:#}"), source.clone(), destination));
                }
            }
        });

    if let Err(e) = spawned {
        log::warn!("{unstarted}: {e}");
        emit(edit_failed(ErrorCode::ClipWrite, format!("{unstarted}: {e}"), about.0, about.1));
    }
}

pub fn trim_clip(emit: Emit, request: norisk_ipc::TrimClipRequest) {
    spawn_export(
        emit,
        "nrc-trim",
        "Trim failed",
        "could not start the trim",
        request.source.clone(),
        request.destination.clone(),
        move |_| {
            let started = Instant::now();
            let result = crate::trim::trim(
                &request.source,
                &request.destination,
                request.start_seconds,
                request.end_seconds,
                request.video_start_seconds,
                request.video_end_seconds,
                &request.levels,
            )?;
            log::info!(
                "Trimmed {:.1}s out of {} in {} ms",
                result.end_seconds - result.start_seconds,
                request.source.display(),
                started.elapsed().as_millis()
            );
            Ok(CaptureToLauncher::ClipTrimmed(norisk_ipc::TrimmedClip {
                path: result.path,
                source: request.source,
                duration_seconds: result.duration_seconds,
                size_bytes: result.size_bytes,
                start_seconds: result.start_seconds,
                end_seconds: result.end_seconds,
            }))
        },
    );
}

fn edit_failed(
    code: ErrorCode,
    message: String,
    source: PathBuf,
    destination: PathBuf,
) -> CaptureToLauncher {
    CaptureToLauncher::Error(CaptureError {
        code,
        message,
        recoverable: true,
        source: Some(source),
        destination: Some(destination),
    })
}
