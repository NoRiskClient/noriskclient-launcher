use crate::state::profile_state::WindowSize;
use tauri::{LogicalRect, LogicalSize, Monitor, Runtime, Window};

pub type ScreenArea = LogicalRect<i32, u32>;

pub fn desktop_size(screens: &[ScreenArea]) -> LogicalSize<u32> {
    let span = |edges: fn(&ScreenArea) -> (i32, u32)| {
        let first = screens.iter().map(|screen| edges(screen).0).min().unwrap_or(0);
        let last = screens.iter().map(edges).map(|(start, length)| start + length as i32).max().unwrap_or(0);
        (last - first) as u32
    };
    LogicalSize::new(
        span(|screen| (screen.position.x, screen.size.width)),
        span(|screen| (screen.position.y, screen.size.height)),
    )
}

pub fn fit_to_desktop(wanted: WindowSize, desktop: LogicalSize<u32>, usable: LogicalSize<u32>) -> WindowSize {
    if wanted.width <= desktop.width && wanted.height <= desktop.height {
        return wanted;
    }
    WindowSize { width: wanted.width.min(usable.width), height: wanted.height.min(usable.height) }
}

pub fn fit_to_screens<R: Runtime>(wanted: WindowSize, window: &Window<R>) -> WindowSize {
    let (Ok(Some(primary)), Ok(monitors)) = (window.primary_monitor(), window.available_monitors()) else {
        return wanted;
    };
    let screens: Vec<ScreenArea> = monitors
        .iter()
        .map(|monitor| ScreenArea {
            position: monitor.position().to_logical(game_scale(monitor)),
            size: monitor.size().to_logical(game_scale(monitor)),
        })
        .collect();
    let usable = primary.work_area().size.to_logical(game_scale(&primary));
    fit_to_desktop(wanted, desktop_size(&screens), usable)
}

fn game_scale(monitor: &Monitor) -> f64 {
    if cfg!(target_os = "macos") { monitor.scale_factor() } else { 1.0 }
}
