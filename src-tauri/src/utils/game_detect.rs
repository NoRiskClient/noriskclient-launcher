
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenApp {
    pub pid: u32,
    pub executable: String,
    pub name: String,
}

const SHELL_CLASSES: &[&str] = &[
    "Progman",
    "WorkerW",
    "Shell_TrayWnd",
    "Shell_SecondaryTrayWnd",
    "Windows.UI.Core.CoreWindow",
    "ForegroundStaging",
    "XamlExplorerHostIslandWindow",
    "MultitaskingViewFrame",
    "TaskListThumbnailWnd",
];

pub const NOT_PROGRAMS: &[&str] = &[
    "explorer.exe",
    "searchhost.exe",
    "searchapp.exe",
    "startmenuexperiencehost.exe",
    "shellexperiencehost.exe",
    "applicationframehost.exe",
    "textinputhost.exe",
    "lockapp.exe",
    "systemsettings.exe",
    "dwm.exe",
    "sihost.exe",
    "widgets.exe",
    "widgetservice.exe",
    "phoneexperiencehost.exe",
];

#[cfg(not(any(windows, target_os = "macos")))]
pub fn open_apps() -> Vec<OpenApp> {
    Vec::new()
}

#[cfg(not(any(windows, target_os = "macos")))]
pub fn foreground_app() -> Option<OpenApp> {
    None
}

#[cfg(windows)]
pub fn open_apps() -> Vec<OpenApp> {
    use windows::Win32::Foundation::{BOOL, HWND, LPARAM, RECT, TRUE};
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetWindowRect, GetWindowTextLengthW, IsWindowVisible,
    };

    struct Found {
        apps: Vec<(OpenApp, i64)>,
    }

    unsafe extern "system" fn visit(window: HWND, param: LPARAM) -> BOOL {
        let found = &mut *(param.0 as *mut Found);

        if !IsWindowVisible(window).as_bool() || GetWindowTextLengthW(window) == 0 {
            return TRUE;
        }

        let Some(app) = describe(window) else {
            return TRUE;
        };

        let mut rect = RECT::default();
        let area = if GetWindowRect(window, &mut rect).is_ok() {
            (rect.right - rect.left).max(0) as i64 * (rect.bottom - rect.top).max(0) as i64
        } else {
            0
        };

        match found
            .apps
            .iter_mut()
            .find(|(seen, _)| seen.executable == app.executable)
        {
            Some((seen, best)) if area > *best => {
                *seen = app;
                *best = area;
            }
            Some(_) => {}
            None => found.apps.push((app, area)),
        }

        TRUE
    }

    let mut found = Found { apps: Vec::new() };
    unsafe {
        let _ = EnumWindows(Some(visit), LPARAM(&mut found as *mut Found as isize));
    }

    found.apps.sort_by(|(_, a), (_, b)| b.cmp(a));
    found.apps.into_iter().map(|(app, _)| app).collect()
}

#[cfg(windows)]
pub fn foreground_app() -> Option<OpenApp> {
    use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, IsWindowVisible};

    unsafe {
        let window = GetForegroundWindow();
        if window.0.is_null() || !IsWindowVisible(window).as_bool() {
            return None;
        }
        describe(window)
    }
}

#[cfg(windows)]
unsafe fn describe(window: windows::Win32::Foundation::HWND) -> Option<OpenApp> {
    use windows::Win32::UI::WindowsAndMessaging::{
        GetClassNameW, GetWindowTextW, GetWindowThreadProcessId,
    };

    let mut class = [0u16; 128];
    let written = GetClassNameW(window, &mut class);
    let class = String::from_utf16_lossy(&class[..written.max(0) as usize]);
    if SHELL_CLASSES.iter().any(|shell| class == *shell) {
        return None;
    }

    let mut pid = 0u32;
    GetWindowThreadProcessId(window, Some(&mut pid));
    if pid == 0 || pid == std::process::id() {
        return None;
    }

    let executable = executable_of(pid)?;
    if NOT_PROGRAMS.contains(&executable.as_str()) {
        return None;
    }

    let mut title = [0u16; 256];
    let written = GetWindowTextW(window, &mut title);
    let title = String::from_utf16_lossy(&title[..written.max(0) as usize]);

    Some(OpenApp {
        pid,
        name: display_name(&title, &executable),
        executable,
    })
}

#[cfg(windows)]
fn executable_of(pid: u32) -> Option<String> {
    use windows::core::PWSTR;
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_FORMAT,
        PROCESS_QUERY_LIMITED_INFORMATION,
    };

    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;

        let mut buffer = [0u16; 260];
        let mut length = buffer.len() as u32;
        let ok = QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_FORMAT(0),
            PWSTR(buffer.as_mut_ptr()),
            &mut length,
        );
        let _ = CloseHandle(handle);
        ok.ok()?;

        let path = String::from_utf16_lossy(&buffer[..length as usize]);
        Some(
            std::path::Path::new(&path)
                .file_name()?
                .to_string_lossy()
                .to_lowercase(),
        )
    }
}

pub fn display_name(title: &str, executable: &str) -> String {
    let title = title.trim();

    let mut trimmed = title;
    for separator in [" - ", " — ", " | ", "|", "—"] {
        trimmed = trimmed.split(separator).next().unwrap_or(trimmed);
    }
    let trimmed = trimmed.trim();

    let name = if trimmed.len() >= 2 { trimmed } else { title };

    if name.len() >= 2 {
        return name.chars().take(60).collect();
    }

    executable
        .strip_suffix(".exe")
        .unwrap_or(executable)
        .to_string()
}

#[cfg(target_os = "macos")]
pub fn open_apps() -> Vec<OpenApp> {
    serde_json::from_str(&norisk_capture::macos::open_apps(false)).unwrap_or_default()
}

#[cfg(target_os = "macos")]
pub fn foreground_app() -> Option<OpenApp> {
    let apps: Vec<OpenApp> = serde_json::from_str(&norisk_capture::macos::open_apps(true)).unwrap_or_default();
    apps.into_iter().next()
}
