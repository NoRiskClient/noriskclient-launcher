use noriskclient_launcher_v3_lib::minecraft::launch::window_size::{desktop_size, fit_to_desktop, ScreenArea};
use noriskclient_launcher_v3_lib::state::profile_state::WindowSize;
use tauri::{LogicalPosition, LogicalSize};

fn full_hd_at(x: i32, y: i32) -> ScreenArea {
    ScreenArea { position: LogicalPosition::new(x, y), size: LogicalSize::new(1920, 1080) }
}

fn opened(width: u32, height: u32, screens: &[ScreenArea]) -> (u32, u32) {
    let without_taskbar = LogicalSize::new(1920, 1032);
    let size = fit_to_desktop(WindowSize { width, height }, desktop_size(screens), without_taskbar);
    (size.width, size.height)
}

#[test]
fn a_window_larger_than_the_screens_is_cut_to_the_main_screen() {
    let three_screens = [full_hd_at(-1920, 0), full_hd_at(0, 0), full_hd_at(1920, 0)];
    assert_eq!(opened(3840, 2160, &three_screens), (1920, 1032));
    assert_eq!(opened(3840, 2160, &[full_hd_at(0, 0)]), (1920, 1032));
}

#[test]
fn a_window_that_fits_keeps_its_size() {
    let three_screens = [full_hd_at(-1920, 0), full_hd_at(0, 0), full_hd_at(1920, 0)];
    assert_eq!(opened(5760, 1080, &three_screens), (5760, 1080));
    assert_eq!(opened(1920, 1080, &[full_hd_at(0, 0)]), (1920, 1080));
    assert_eq!(opened(854, 480, &[full_hd_at(0, 0)]), (854, 480));
}
