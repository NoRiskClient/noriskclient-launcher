use crate::error::AppError;
#[cfg(desktop)]
use std::sync::atomic::{AtomicBool, Ordering};
#[cfg(desktop)]
use tauri::{AppHandle, Manager};

#[cfg(desktop)]
static STARTING: AtomicBool = AtomicBool::new(true);
#[cfg(desktop)]
pub const TITLE: &str = "NoRisk Launcher - Startup Failed";

pub fn message(error: &AppError) -> String {
    compose(&error.to_string(), advice(error))
}

fn compose(reason: &str, advice: Option<&str>) -> String {
    ["The NoRisk Launcher could not start.", reason]
        .into_iter()
        .chain(advice)
        .chain(["Support: https://discord.norisk.gg"])
        .collect::<Vec<_>>()
        .join("\n\n")
}

fn advice(error: &AppError) -> Option<&'static str> {
    match error {
        AppError::Database(_) | AppError::DatabaseUnavailable(_) => Some(concat!(
            "If that does not help:\n",
            "\"Reset database and restart\" keeps the old database as ",
            "app.db.broken.<time> and restores your profiles from ",
            "profiles.json.migrated."
        )),
        AppError::FileAccess { .. } => Some(concat!(
            "Check that your user may read and write this file and that no other ",
            "program, such as an antivirus or OneDrive, blocks it. Then start again."
        )),
        AppError::MainWindow(_) if cfg!(windows) => Some(concat!(
            "The launcher needs the Microsoft Edge WebView2 Runtime. Install or ",
            "repair it, restart your PC and start the launcher again:\n",
            "https://developer.microsoft.com/microsoft-edge/webview2"
        )),
        _ => None,
    }
}

#[cfg(desktop)]
pub fn window_error(app: &AppHandle, error: tauri::Error) -> AppError {
    match (error, app.path().app_local_data_dir()) {
        (tauri::Error::Io(source), Ok(path)) => AppError::FileAccess { path, source },
        (error, _) => AppError::MainWindow(error),
    }
}

#[cfg(desktop)]
pub fn quit(error: &AppError) -> ! {
    log::error!("CRITICAL: The launcher could not start: {error}");
    show(&message(error));
    std::process::exit(1);
}

#[cfg(desktop)]
pub fn startup_finished() {
    STARTING.store(false, Ordering::Relaxed);
}

#[cfg(desktop)]
pub fn watch_for_panics() {
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |panic| {
        default_hook(panic);
        log::error!("CRITICAL: {panic}");
        if STARTING.load(Ordering::Relaxed) {
            show(&compose(panic.payload_as_str().unwrap_or("Unknown error"), None));
        }
    }));
}

#[cfg(target_os = "linux")]
fn show(text: &str) {
    use gtk::prelude::*;

    if !gtk::is_initialized_main_thread() {
        return;
    }
    let dialog = gtk::MessageDialog::new(
        None::<&gtk::Window>,
        gtk::DialogFlags::MODAL,
        gtk::MessageType::Error,
        gtk::ButtonsType::Close,
        text,
    );
    dialog.set_title(TITLE);
    dialog.run();
}

#[cfg(windows)]
fn show(text: &str) {
    use windows::core::HSTRING;
    use windows::Win32::UI::WindowsAndMessaging::{
        MessageBoxW, MB_ICONERROR, MB_OK, MB_SETFOREGROUND,
    };

    let text = HSTRING::from(text);
    let shown = std::thread::spawn(move || unsafe {
        MessageBoxW(None, &text, &HSTRING::from(TITLE), MB_OK | MB_ICONERROR | MB_SETFOREGROUND)
    });
    let _ = shown.join();
}

#[cfg(target_os = "macos")]
fn show(_text: &str) {}
