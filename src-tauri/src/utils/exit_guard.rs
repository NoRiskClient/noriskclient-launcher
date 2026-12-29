#[cfg(desktop)]
use std::sync::atomic::{AtomicBool, Ordering};
#[cfg(all(desktop, not(target_os = "macos")))]
use std::time::Duration;
#[cfg(desktop)]
use tauri::{AppHandle, Manager, Runtime};

#[cfg(all(desktop, not(target_os = "macos")))]
const EXIT_DEADLINE: Duration = Duration::from_secs(10);

#[cfg(desktop)]
static EXITING: AtomicBool = AtomicBool::new(false);

#[cfg(desktop)]
pub fn begin<R: Runtime>(app: &AppHandle<R>) {
    if EXITING.swap(true, Ordering::SeqCst) {
        return;
    }
    log::info!("[Exit] Exit requested, hiding windows");
    for (label, window) in app.webview_windows() {
        if let Err(e) = window.hide() {
            log::warn!("[Exit] Could not hide window {label}: {e}");
        }
    }
    #[cfg(not(target_os = "macos"))]
    arm_deadline();
}

#[cfg(desktop)]
pub fn ends_with_the_session() -> bool {
    cfg!(target_os = "windows") && !EXITING.load(Ordering::SeqCst)
}

#[cfg(all(desktop, not(target_os = "macos")))]
fn arm_deadline() {
    let spawned = std::thread::Builder::new()
        .name("nrc-exit-deadline".into())
        .spawn(|| {
            std::thread::sleep(EXIT_DEADLINE);
            log::error!("[Exit] Shutdown did not finish within {EXIT_DEADLINE:?}, forcing exit");
            std::process::exit(0);
        });
    if let Err(e) = spawned {
        log::warn!("[Exit] Could not start the exit deadline: {e}");
    }
}

pub fn step<T>(name: &str, run: impl FnOnce() -> T) -> T {
    log::info!("[Exit] {name}");
    let result = run();
    log::info!("[Exit] {name} done");
    result
}
