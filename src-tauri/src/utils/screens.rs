use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScreenInfo {
    pub device: String,
    pub width: u32,
    pub height: u32,
    pub primary: bool,
}

#[cfg(windows)]
pub fn list() -> Vec<ScreenInfo> {
    use windows::Win32::Foundation::{BOOL, LPARAM, RECT};
    use windows::Win32::Graphics::Gdi::{
        EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFO, MONITORINFOEXW,
    };
    use windows::Win32::UI::WindowsAndMessaging::MONITORINFOF_PRIMARY;

    unsafe extern "system" fn visit(monitor: HMONITOR, _: HDC, _: *mut RECT, found: LPARAM) -> BOOL {
        let found = &mut *(found.0 as *mut Vec<ScreenInfo>);

        let mut info = MONITORINFOEXW::default();
        info.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
        if !GetMonitorInfoW(monitor, &mut info as *mut MONITORINFOEXW as *mut MONITORINFO).as_bool() {
            return true.into();
        }
        let area = info.monitorInfo.rcMonitor;
        let end = info.szDevice.iter().position(|&c| c == 0).unwrap_or(info.szDevice.len());

        found.push(ScreenInfo {
            device: String::from_utf16_lossy(&info.szDevice[..end]),
            width: (area.right - area.left).max(0) as u32,
            height: (area.bottom - area.top).max(0) as u32,
            primary: info.monitorInfo.dwFlags & MONITORINFOF_PRIMARY != 0,
        });
        true.into()
    }

    let mut found: Vec<ScreenInfo> = Vec::new();
    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(visit), LPARAM(&mut found as *mut _ as isize));
    }
    found.sort_by_key(|screen| (!screen.primary, screen.device.clone()));
    found
}

#[cfg(target_os = "macos")]
pub fn list() -> Vec<ScreenInfo> {
    let mut found: Vec<ScreenInfo> =
        serde_json::from_str(&norisk_capture::macos::screens()).unwrap_or_default();
    found.sort_by_key(|screen| (!screen.primary, screen.device.clone()));
    found
}

#[cfg(target_os = "linux")]
pub fn list() -> Vec<ScreenInfo> {
    let Ok(entries) = std::fs::read_dir("/sys/class/drm") else {
        return Vec::new();
    };
    let mut found: Vec<ScreenInfo> = entries
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            let (card, connector) = name.split_once('-')?;
            if !card.starts_with("card") || card[4..].contains(|c: char| !c.is_ascii_digit()) {
                return None;
            }
            let path = entry.path();
            let status = std::fs::read_to_string(path.join("status")).ok()?;
            if status.trim() != "connected" {
                return None;
            }
            let modes = std::fs::read_to_string(path.join("modes")).unwrap_or_default();
            let (width, height) = modes
                .lines()
                .next()
                .and_then(|mode| mode.split_once('x'))
                .map(|(w, h)| {
                    let h: String = h.chars().take_while(char::is_ascii_digit).collect();
                    (w.parse().unwrap_or(0), h.parse().unwrap_or(0))
                })
                .unwrap_or((0, 0));
            Some(ScreenInfo { device: connector.to_string(), width, height, primary: false })
        })
        .collect();
    found.sort_by(|a, b| a.device.cmp(&b.device));
    if let Some(first) = found.first_mut() {
        first.primary = true;
    }
    found
}

#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
pub fn list() -> Vec<ScreenInfo> {
    Vec::new()
}
