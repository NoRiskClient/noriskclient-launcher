use tauri::{AppHandle, Manager};
use tauri::{WebviewUrl, WebviewWindowBuilder};

use crate::error::Result;

pub const OVERLAY_LABEL: &str = "clip-overlay";

const WIDTH: f64 = 340.0;
const HEIGHT: f64 = 96.0;

const MARGIN: f64 = 24.0;

const TOP_MARGIN: f64 = 110.0;

#[derive(Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Presentation {
    Window,
    Native,
    Notification,
}

static PRESENTATION: std::sync::OnceLock<Presentation> = std::sync::OnceLock::new();

pub fn presentation() -> Presentation {
    PRESENTATION.get().copied().unwrap_or(Presentation::Window)
}

pub fn create(app: &AppHandle) -> Result<()> {
    if app.get_webview_window(OVERLAY_LABEL).is_some() {
        return Ok(());
    }

    let builder = WebviewWindowBuilder::new(
        app,
        OVERLAY_LABEL,
        WebviewUrl::App("clip-overlay.html".into()),
    )
    .title("NoRiskClient Clip")
    .inner_size(WIDTH, HEIGHT);

    #[cfg(target_os = "linux")]
    let builder = builder.resizable(true).min_inner_size(WIDTH, HEIGHT).max_inner_size(WIDTH, HEIGHT);

    #[cfg(not(target_os = "linux"))]
    let builder = builder.resizable(false);

    let window = builder
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .focused(false)
        .visible(false)
        .build()?;

    #[cfg(target_os = "macos")]
    {
        window.set_ignore_cursor_events(true)?;
        window.set_visible_on_all_workspaces(true)?;
    }

    position(&window);

    #[cfg(windows)]
    make_click_through(&window);

    #[cfg(target_os = "linux")]
    {
        let overlay = window.clone();
        let handle = app.clone();
        window.run_on_main_thread(move || {
            let chosen = linux::prepare(&overlay);
            if chosen == Presentation::Native {
                super::clip_toast_x11::install_fonts(&handle);
            }
            let _ = PRESENTATION.set(chosen);
        })?;
    }

    log::info!("Clip overlay ready");
    Ok(())
}

fn position(window: &tauri::WebviewWindow) {
    let Some(monitor) = target_monitor(window) else {
        return;
    };

    let scale = monitor.scale_factor();
    let origin = monitor.position().to_logical::<f64>(scale);

    let x = origin.x + MARGIN;
    let y = origin.y + TOP_MARGIN;

    let _ = window.set_position(tauri::LogicalPosition::new(x, y));
}

fn target_monitor(window: &tauri::WebviewWindow) -> Option<tauri::Monitor> {
    #[cfg(windows)]
    if let Some((x, y)) = foreground_centre() {
        if let Ok(Some(monitor)) = window.monitor_from_point(x, y) {
            return Some(monitor);
        }
    }
    window.primary_monitor().ok().flatten()
}

#[cfg(windows)]
fn foreground_centre() -> Option<(f64, f64)> {
    use windows::Win32::Foundation::RECT;
    use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowRect};

    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.0.is_null() {
            return None;
        }
        let mut rect = RECT::default();
        GetWindowRect(hwnd, &mut rect).ok()?;
        Some((
            (rect.left as f64 + rect.right as f64) / 2.0,
            (rect.top as f64 + rect.bottom as f64) / 2.0,
        ))
    }
}

#[cfg(windows)]
fn make_click_through(window: &tauri::WebviewWindow) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{
        GetWindowLongPtrW, SetWindowLongPtrW, GWL_EXSTYLE, WS_EX_LAYERED, WS_EX_NOACTIVATE,
        WS_EX_TRANSPARENT,
    };

    let Ok(handle) = window.hwnd() else {
        log::warn!("Clip overlay has no window handle; it may swallow clicks");
        return;
    };

    unsafe {
        let hwnd = HWND(handle.0);
        let current = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        let wanted =
            current | (WS_EX_TRANSPARENT.0 | WS_EX_LAYERED.0 | WS_EX_NOACTIVATE.0) as isize;
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, wanted);
    }
}

pub fn show(app: &AppHandle) {
    let Some(window) = app.get_webview_window(OVERLAY_LABEL) else {
        log::warn!("Asked to show the clip overlay, but the window does not exist");
        return;
    };
    log::debug!("Showing the clip overlay");

    position(&window);

    #[cfg(target_os = "macos")]
    let _ = window.show();

    #[cfg(target_os = "linux")]
    {
        if presentation() == Presentation::Notification {
            return;
        }
        let _ = window.show();
        let _ = window.set_ignore_cursor_events(true);
    }

    #[cfg(windows)]
    {
        use windows::Win32::Foundation::HWND;
        use windows::Win32::UI::WindowsAndMessaging::{
            SetWindowPos, ShowWindow, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
            SWP_SHOWWINDOW, SW_SHOWNOACTIVATE,
        };

        match window.hwnd() {
            Ok(handle) => unsafe {
                let hwnd = HWND(handle.0);
                let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
                let _ = SetWindowPos(
                    hwnd,
                    HWND_TOPMOST,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
                );
            },
            Err(e) => {
                log::warn!("The clip overlay has no window handle, showing it may steal focus: {e}");
                let _ = window.show();
            }
        }
    }
}

pub fn hide(app: &AppHandle) {
    let Some(window) = app.get_webview_window(OVERLAY_LABEL) else {
        return;
    };

    #[cfg(windows)]
    if let Ok(handle) = window.hwnd() {
        use windows::Win32::Foundation::HWND;
        use windows::Win32::UI::WindowsAndMessaging::{ShowWindow, SW_HIDE};

        unsafe {
            let _ = ShowWindow(HWND(handle.0), SW_HIDE);
        }
        return;
    }

    let _ = window.hide();
}

#[cfg(target_os = "linux")]
pub async fn notify(summary: &str, body: &str) -> Result<()> {
    let connection = zbus::Connection::session()
        .await
        .map_err(|e| crate::error::AppError::Other(format!("no session bus: {e}")))?;
    let hints: std::collections::HashMap<&str, zbus::zvariant::Value> =
        [("urgency", zbus::zvariant::Value::U8(1)), ("transient", zbus::zvariant::Value::Bool(true))].into();
    connection
        .call_method(
            Some("org.freedesktop.Notifications"),
            "/org/freedesktop/Notifications",
            Some("org.freedesktop.Notifications"),
            "Notify",
            &("NoRiskClient", 0u32, "gg.norisk.NoRiskClientLauncherV3", summary, body, Vec::<&str>::new(), hints, 4000i32),
        )
        .await
        .map_err(|e| crate::error::AppError::Other(format!("the notification was refused: {e}")))?;
    Ok(())
}

#[cfg(target_os = "linux")]
mod linux {
    use std::ffi::{c_int, c_void, CStr};

    use gtk::glib::object::ObjectType;
    use gtk::prelude::*;

    use super::{Presentation, MARGIN, TOP_MARGIN};

    const LIBRARY: &CStr = c"libgtk-layer-shell.so.0";
    const EDGE_LEFT: c_int = 0;
    const EDGE_TOP: c_int = 2;
    const LAYER_OVERLAY: c_int = 3;

    pub fn prepare(window: &tauri::WebviewWindow) -> Presentation {
        let on_wayland = gtk::gdk::Display::default()
            .is_some_and(|display| display.type_().name() == "GdkWaylandDisplay");
        if !on_wayland {
            return Presentation::Window;
        }
        let attached = window
            .gtk_window()
            .map_err(|e| e.to_string())
            .and_then(|gtk_window| attach(&gtk_window));
        match attached {
            Ok(()) => {
                log::info!("The clip overlay floats above games through the layer shell");
                Presentation::Window
            }
            Err(reason) if super::super::clip_toast_x11::available() => {
                log::info!("The clip overlay is drawn through XWayland because {reason}");
                Presentation::Native
            }
            Err(reason) => {
                log::info!("Clip toasts become desktop notifications because {reason}");
                Presentation::Notification
            }
        }
    }

    fn attach(window: &gtk::ApplicationWindow) -> Result<(), String> {
        if window.is_realized() {
            return Err("the overlay window was realised too early".into());
        }
        unsafe {
            let library = libc::dlopen(LIBRARY.as_ptr(), libc::RTLD_NOW | libc::RTLD_LOCAL | libc::RTLD_NODELETE);
            if library.is_null() {
                return Err("gtk-layer-shell is not installed".into());
            }
            let symbol = |name: &CStr| {
                let found = libc::dlsym(library, name.as_ptr());
                (!found.is_null()).then_some(found)
            };
            let (Some(supported), Some(init), Some(namespace), Some(layer), Some(anchor), Some(margin)) = (
                symbol(c"gtk_layer_is_supported"),
                symbol(c"gtk_layer_init_for_window"),
                symbol(c"gtk_layer_set_namespace"),
                symbol(c"gtk_layer_set_layer"),
                symbol(c"gtk_layer_set_anchor"),
                symbol(c"gtk_layer_set_margin"),
            ) else {
                return Err("the installed gtk-layer-shell is too old".into());
            };
            let supported: unsafe extern "C" fn() -> c_int = std::mem::transmute(supported);
            if supported() == 0 {
                return Err("this desktop has no layer shell".into());
            }
            let init: unsafe extern "C" fn(*mut c_void) = std::mem::transmute(init);
            let namespace: unsafe extern "C" fn(*mut c_void, *const std::ffi::c_char) = std::mem::transmute(namespace);
            let layer: unsafe extern "C" fn(*mut c_void, c_int) = std::mem::transmute(layer);
            let anchor: unsafe extern "C" fn(*mut c_void, c_int, c_int) = std::mem::transmute(anchor);
            let margin: unsafe extern "C" fn(*mut c_void, c_int, c_int) = std::mem::transmute(margin);

            let handle = window.as_ptr() as *mut c_void;
            init(handle);
            namespace(handle, c"norisk-clip-overlay".as_ptr());
            layer(handle, LAYER_OVERLAY);
            anchor(handle, EDGE_LEFT, 1);
            anchor(handle, EDGE_TOP, 1);
            margin(handle, EDGE_LEFT, MARGIN as c_int);
            margin(handle, EDGE_TOP, TOP_MARGIN as c_int);
        }
        Ok(())
    }
}
