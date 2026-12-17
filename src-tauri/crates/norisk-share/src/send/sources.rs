use norisk_wgc::screen;
use norisk_wgc::wgc::Source;
use norisk_wgc::window::{self, GameWindow};
use windows::Win32::Foundation::{BOOL, HWND, LPARAM, RECT};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
use windows::Win32::Graphics::Gdi::{
    BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC, GetDIBits, GetMonitorInfoW, ReleaseDC, SelectObject, SetStretchBltMode, StretchBlt, BITMAPINFO, BITMAPINFOHEADER,
    BI_RGB, DIB_RGB_COLORS, HALFTONE, HDC, HMONITOR, MONITORINFO, SRCCOPY,
};
use windows::Win32::Storage::Xps::{PrintWindow, PRINT_WINDOW_FLAGS};
use windows::Win32::UI::WindowsAndMessaging::{EnumThreadWindows, GetClassNameW, GetWindowLongW, IsWindowVisible, GWL_EXSTYLE, WS_EX_TOOLWINDOW};

use crate::source::{class_hash, ShareSource, SourceId, Thumbnail};

const PW_RENDERFULLCONTENT: PRINT_WINDOW_FLAGS = PRINT_WINDOW_FLAGS(2);
const MIN_SIDE: i32 = 120;

pub fn game_window() -> Option<SourceId> {
    let mut found: Vec<HWND> = Vec::new();
    unsafe {
        let _ = EnumThreadWindows(GetCurrentThreadId(), Some(collect), LPARAM(&mut found as *mut _ as isize));
    }
    found.into_iter().find(|hwnd| unsafe { IsWindowVisible(*hwnd) }.as_bool() && window_size(*hwnd).is_some_and(|(w, h)| w > 0 && h > 0)).and_then(window_id)
}

unsafe extern "system" fn collect(hwnd: HWND, found: LPARAM) -> BOOL {
    (*(found.0 as *mut Vec<HWND>)).push(hwnd);
    true.into()
}

pub fn list(game: Option<SourceId>) -> Vec<ShareSource> {
    let mut windows: Vec<ShareSource> = window::enumerate()
        .into_iter()
        .filter(|w| w.width >= MIN_SIDE && w.height >= MIN_SIDE && is_pickable(w.hwnd))
        .map(|w| window_source(w, game))
        .collect();
    if let Some(game) = game.filter(|id| windows.iter().all(|w| w.id != *id)) {
        windows.extend(game_source(game));
    }
    windows.sort_by_key(|source| !source.own);
    let screens = screen::screens().into_iter().enumerate().map(|(index, screen)| ShareSource {
        id: SourceId::Screen(screen.monitor.0 as isize),
        title: format!("{} {}", index + 1, screen.device.trim_start_matches(r"\\.\")),
        width: screen.width,
        height: screen.height,
        own: false,
        primary: screen.primary,
    });
    windows.into_iter().chain(screens).collect()
}

fn window_source(window: GameWindow, game: Option<SourceId>) -> ShareSource {
    let id = SourceId::Window { hwnd: window.hwnd.0 as isize, pid: window.pid, class: class_hash(&window.class) };
    ShareSource { id, title: window.title, width: window.width as u32, height: window.height as u32, own: Some(id) == game, primary: false }
}

fn game_source(game: SourceId) -> Option<ShareSource> {
    let Some(Source::Window(hwnd)) = resolve(game) else { return None };
    let (width, height) = window::client_size(hwnd).or_else(|| window_size(hwnd))?;
    Some(ShareSource { id: game, title: "Minecraft".into(), width, height, own: true, primary: false })
}

pub(crate) fn window_id(hwnd: HWND) -> Option<SourceId> {
    if !window::state_of(hwnd).alive {
        return None;
    }
    let mut class = [0u16; 256];
    let length = unsafe { GetClassNameW(hwnd, &mut class) };
    let class = String::from_utf16_lossy(&class[..length.max(0) as usize]);
    Some(SourceId::Window { hwnd: hwnd.0 as isize, pid: window::pid_of(hwnd), class: class_hash(&class) })
}

fn is_pickable(hwnd: HWND) -> bool {
    let tool = unsafe { GetWindowLongW(hwnd, GWL_EXSTYLE) } as u32 & WS_EX_TOOLWINDOW.0 != 0;
    let mut cloaked = 0u32;
    let hidden = unsafe { DwmGetWindowAttribute(hwnd, DWMWA_CLOAKED, &mut cloaked as *mut u32 as *mut _, 4) }.is_ok() && cloaked != 0;
    !tool && !hidden
}

pub(crate) fn resolve(id: SourceId) -> Option<Source> {
    match id {
        SourceId::Window { hwnd, .. } => {
            let hwnd = HWND(hwnd as *mut _);
            (window_id(hwnd) == Some(id)).then_some(Source::Window(hwnd))
        }
        SourceId::Screen(raw) => screen::screens().into_iter().find(|s| s.monitor.0 as isize == raw).map(|s| Source::Screen(s.monitor)),
    }
}

pub fn thumbnail(id: SourceId, max: (u32, u32)) -> Option<Thumbnail> {
    match resolve(id)? {
        Source::Window(hwnd) => window_thumbnail(hwnd, max),
        Source::Screen(monitor) => screen_thumbnail(monitor, max),
    }
}

fn window_thumbnail(hwnd: HWND, max: (u32, u32)) -> Option<Thumbnail> {
    let (width, height) = window::client_size(hwnd).or_else(|| window_size(hwnd))?;
    snapshot((width, height), max, |dc| unsafe { PrintWindow(hwnd, dc, PW_RENDERFULLCONTENT).as_bool() })
}

fn window_size(hwnd: HWND) -> Option<(u32, u32)> {
    let mut rect = RECT::default();
    unsafe { windows::Win32::UI::WindowsAndMessaging::GetWindowRect(hwnd, &mut rect) }.ok()?;
    Some(((rect.right - rect.left).max(0) as u32, (rect.bottom - rect.top).max(0) as u32))
}

fn screen_thumbnail(monitor: HMONITOR, max: (u32, u32)) -> Option<Thumbnail> {
    let mut info = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
    unsafe { GetMonitorInfoW(monitor, &mut info) }.as_bool().then_some(())?;
    let area = info.rcMonitor;
    let size = ((area.right - area.left).max(0) as u32, (area.bottom - area.top).max(0) as u32);
    snapshot(size, max, |dc| unsafe {
        let screen = GetDC(None);
        let copied = BitBlt(dc, 0, 0, size.0 as i32, size.1 as i32, screen, area.left, area.top, SRCCOPY).is_ok();
        ReleaseDC(None, screen);
        copied
    })
}

fn snapshot(size: (u32, u32), max: (u32, u32), draw: impl FnOnce(HDC) -> bool) -> Option<Thumbnail> {
    if size.0 == 0 || size.1 == 0 {
        return None;
    }
    let (width, height) = norisk_wgc::fit_output(size, max);
    unsafe {
        let screen = GetDC(None);
        let full_dc = CreateCompatibleDC(screen);
        let small_dc = CreateCompatibleDC(screen);
        let full = CreateCompatibleBitmap(screen, size.0 as i32, size.1 as i32);
        let small = CreateCompatibleBitmap(screen, width as i32, height as i32);
        let old_full = SelectObject(full_dc, full);
        let old_small = SelectObject(small_dc, small);
        let drawn = draw(full_dc) && {
            SetStretchBltMode(small_dc, HALFTONE);
            StretchBlt(small_dc, 0, 0, width as i32, height as i32, full_dc, 0, 0, size.0 as i32, size.1 as i32, SRCCOPY).as_bool()
        };
        SelectObject(small_dc, old_small);
        SelectObject(full_dc, old_full);
        let rgba = drawn.then(|| read_rgba(small_dc, small, width, height)).flatten();
        let _ = DeleteObject(full);
        let _ = DeleteObject(small);
        let _ = DeleteDC(full_dc);
        let _ = DeleteDC(small_dc);
        ReleaseDC(None, screen);
        rgba.map(|rgba| Thumbnail { width, height, rgba })
    }
}

unsafe fn read_rgba(dc: HDC, bitmap: windows::Win32::Graphics::Gdi::HBITMAP, width: u32, height: u32) -> Option<Vec<u8>> {
    let mut info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width as i32,
            biHeight: -(height as i32),
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut pixels = vec![0u8; width as usize * height as usize * 4];
    let lines = GetDIBits(dc, bitmap, 0, height, Some(pixels.as_mut_ptr() as *mut _), &mut info, DIB_RGB_COLORS);
    if lines != height as i32 {
        return None;
    }
    bgra_to_rgba(&mut pixels);
    Some(pixels)
}

fn bgra_to_rgba(pixels: &mut [u8]) {
    for pixel in pixels.chunks_exact_mut(4) {
        pixel.swap(0, 2);
        pixel[3] = 255;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_thread_without_windows_has_no_game_window() {
        assert_eq!(game_window(), None);
        assert!(list(Some(SourceId::Window { hwnd: 1, pid: 1, class: 1 })).iter().all(|s| !s.own));
    }

    #[test]
    fn bgra_turns_into_opaque_rgba() {
        let mut pixels = vec![1, 2, 3, 0, 4, 5, 6, 9];
        bgra_to_rgba(&mut pixels);
        assert_eq!(pixels, vec![3, 2, 1, 255, 6, 5, 4, 255]);
    }

    #[test]
    fn screens_are_listed_after_windows_and_resolve() {
        let sources = list(None);
        let first_screen = sources.iter().position(|s| matches!(s.id, SourceId::Screen(_)));
        if let Some(first) = first_screen {
            assert!(sources[first..].iter().all(|s| matches!(s.id, SourceId::Screen(_))));
            assert!(resolve(sources[first].id).is_some());
            let thumb = thumbnail(sources[first].id, (160, 90)).expect("screen thumbnail");
            assert!(thumb.width <= 160 && thumb.height <= 90);
            assert_eq!(thumb.rgba.len(), (thumb.width * thumb.height * 4) as usize);
        }
    }
}
