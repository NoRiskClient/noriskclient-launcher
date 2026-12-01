use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};

pub const STREAMING_DETECTED_EVENT: &str = "streaming-detected";

const STREAMING_APPS: &[&str] = &[
    "obs",
    "obs32",
    "obs64",
    "streamlabs obs",
    "streamlabs desktop",
    "xsplit.core",
    "xsplit.broadcaster",
    "twitchstudio",
    "twitch studio",
    "meld studio",
    "meldstudio",
    "prismlivestudio",
];

const UNKNOWN: u8 = 0;
const NOT_STREAMING: u8 = 1;
const STREAMING: u8 = 2;

static DETECTED: AtomicU8 = AtomicU8::new(UNKNOWN);
static WATCHING: AtomicBool = AtomicBool::new(false);

pub fn set_watching(watching: bool) {
    WATCHING.store(watching, Ordering::Relaxed);
}

pub fn is_streaming_app(process_name: &str) -> bool {
    let name = process_name.trim().to_ascii_lowercase();
    let name = name.strip_suffix(".exe").unwrap_or(&name);
    STREAMING_APPS.contains(&name)
}

pub fn any_streaming_app<'a>(process_names: impl IntoIterator<Item = &'a str>) -> bool {
    process_names.into_iter().any(is_streaming_app)
}

pub fn streaming_detected() -> Option<bool> {
    match DETECTED.load(Ordering::Relaxed) {
        UNKNOWN => None,
        value => Some(value == STREAMING),
    }
}

#[cfg(desktop)]
pub fn spawn(app: tauri::AppHandle) {
    use std::time::Duration;
    use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System};
    use tauri::Emitter;

    tauri::async_runtime::spawn(async move {
        let mut system = Some(System::new());
        let mut interval = tokio::time::interval(Duration::from_secs(5));
        interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            interval.tick().await;
            let detected = if WATCHING.load(Ordering::Relaxed) {
                let mut scanner = system.take().unwrap_or_default();
                let scan = tauri::async_runtime::spawn_blocking(move || {
                    scanner.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::nothing());
                    let found = any_streaming_app(scanner.processes().values().filter_map(|process| process.name().to_str()));
                    (scanner, found)
                })
                .await;
                match scan {
                    Ok((scanner, found)) => {
                        system = Some(scanner);
                        found
                    }
                    Err(e) => {
                        log::warn!("[StreamerMode] Process scan failed: {e}");
                        continue;
                    }
                }
            } else {
                false
            };
            let value = if detected { STREAMING } else { NOT_STREAMING };
            if DETECTED.swap(value, Ordering::Relaxed) != value {
                log::info!("[StreamerMode] Streaming software running: {detected}");
                if let Err(e) = app.emit(STREAMING_DETECTED_EVENT, detected) {
                    log::warn!("[StreamerMode] Could not emit detection change: {e}");
                }
            }
        }
    });
}
