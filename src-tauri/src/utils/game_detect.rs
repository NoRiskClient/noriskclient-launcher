
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenApp {
    pub pid: u32,
    pub executable: String,
    pub name: String,
}

#[cfg(windows)]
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

#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
pub fn open_apps() -> Vec<OpenApp> {
    Vec::new()
}

#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
pub fn foreground_app() -> Option<OpenApp> {
    None
}

#[cfg(target_os = "linux")]
pub use linux::{foreground_app, open_apps, running};

#[cfg(target_os = "linux")]
mod linux {
    use std::collections::HashSet;
    use std::process::Command;

    use super::{display_name, OpenApp};

    const NOT_GAMES: &[&str] = &[
        "Hyprland", "Xwayland", "kwin_wayland", "kwin_x11", "gnome-shell", "sway", "mutter", "plasmashell",
        "Xorg", "noriskclient-launcher-v3", "norisk-capture", "WebKitWebProcess", "WebKitNetworkProcess",
        "pipewire", "wireplumber", "xdg-desktop-portal", "xdg-desktop-portal-hyprland", "xdg-desktop-portal-kde",
        "xdg-desktop-portal-gnome", "xdg-desktop-portal-gtk", "quickshell", "qs", "waybar", "swaync", "dunst", "mako",
        "kitty", "alacritty", "foot", "wezterm-gui", "konsole", "gnome-terminal-server",
    ];

    fn compositor() -> Option<&'static str> {
        if std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE").is_some() {
            Some("hyprland")
        } else if std::env::var_os("SWAYSOCK").is_some() {
            Some("sway")
        } else if std::env::var_os("DISPLAY").is_some() {
            Some("x11")
        } else {
            None
        }
    }

    fn wayland_session() -> bool {
        std::env::var_os("WAYLAND_DISPLAY").is_some()
            || std::env::var("XDG_SESSION_TYPE").is_ok_and(|kind| kind == "wayland")
    }

    mod x11 {
        use x11rb::connection::Connection;
        use x11rb::protocol::xproto::{Atom, AtomEnum, ConnectionExt, Window};
        use x11rb::rust_connection::RustConnection;

        fn atom(connection: &RustConnection, name: &str) -> Option<Atom> {
            Some(connection.intern_atom(false, name.as_bytes()).ok()?.reply().ok()?.atom)
        }

        fn windows_property(connection: &RustConnection, window: Window, property: Atom) -> Vec<Window> {
            connection
                .get_property(false, window, property, AtomEnum::WINDOW, 0, 4096)
                .ok()
                .and_then(|cookie| cookie.reply().ok())
                .and_then(|reply| reply.value32().map(|values| values.collect()))
                .unwrap_or_default()
        }

        fn text(connection: &RustConnection, window: Window, property: Atom, kind: Atom) -> Option<Vec<u8>> {
            let reply = connection.get_property(false, window, property, kind, 0, 1024).ok()?.reply().ok()?;
            (!reply.value.is_empty()).then_some(reply.value)
        }

        pub fn windows() -> Option<Vec<(u32, String, bool)>> {
            let (connection, screen) = x11rb::connect(None).ok()?;
            let root = connection.setup().roots.get(screen)?.root;
            let client_list = atom(&connection, "_NET_CLIENT_LIST")?;
            let active_window = atom(&connection, "_NET_ACTIVE_WINDOW")?;
            let wm_pid = atom(&connection, "_NET_WM_PID")?;
            let wm_name = atom(&connection, "_NET_WM_NAME")?;
            let utf8 = atom(&connection, "UTF8_STRING")?;
            let active = windows_property(&connection, root, active_window).first().copied().unwrap_or(0);
            let clients = windows_property(&connection, root, client_list);
            Some(
                clients
                    .into_iter()
                    .filter_map(|window| {
                        let pid = connection
                            .get_property(false, window, wm_pid, AtomEnum::CARDINAL, 0, 1)
                            .ok()?
                            .reply()
                            .ok()?
                            .value32()?
                            .next()?;
                        let title = text(&connection, window, wm_name, utf8)
                            .or_else(|| text(&connection, window, AtomEnum::WM_NAME.into(), AtomEnum::STRING.into()))
                            .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
                            .unwrap_or_default();
                        let class = text(&connection, window, AtomEnum::WM_CLASS.into(), AtomEnum::STRING.into())
                            .and_then(|bytes| {
                                bytes
                                    .split(|&byte| byte == 0)
                                    .filter(|part| !part.is_empty())
                                    .nth(1)
                                    .map(|part| String::from_utf8_lossy(part).into_owned())
                            })
                            .unwrap_or_default();
                        Some((pid, format!("{class}\u{1f}{title}"), window == active))
                    })
                    .collect(),
            )
        }
    }

    fn json(program: &str, args: &[&str]) -> Option<serde_json::Value> {
        let output = Command::new(program).args(args).output().ok()?;
        output.status.success().then(|| serde_json::from_slice(&output.stdout).ok()).flatten()
    }

    pub fn executable(pid: u32) -> Option<String> {
        let exe = std::fs::read_link(format!("/proc/{pid}/exe")).ok()?;
        let name = exe.file_name()?.to_string_lossy().into_owned();
        if name.contains("wine") || name.contains("preloader") || name == "proton" {
            let cmdline = std::fs::read(format!("/proc/{pid}/cmdline")).ok()?;
            let first = cmdline.split(|&b| b == 0).next()?;
            let first = String::from_utf8_lossy(first);
            let windows_name = first.rsplit(['\\', '/']).next()?.to_string();
            if !windows_name.is_empty() {
                return Some(windows_name);
            }
        }
        Some(name)
    }

    fn app_name(class: &str, title: &str, executable: &str) -> String {
        let class = class.rsplit('.').next().unwrap_or(class).trim();
        if class.is_empty() || class.starts_with("steam_app") || class.eq_ignore_ascii_case("java") {
            return display_name(title, executable);
        }
        let mut chars = class.chars();
        chars.next().map_or_else(String::new, |first| first.to_uppercase().chain(chars).collect())
    }

    fn app(pid: u32, title: &str) -> Option<OpenApp> {
        if pid == 0 || pid == std::process::id() {
            return None;
        }
        let executable = executable(pid)?;
        if NOT_GAMES.iter().any(|skip| skip.eq_ignore_ascii_case(&executable)) {
            return None;
        }
        let (class, title) = title.split_once('\u{1f}').unwrap_or(("", title));
        Some(OpenApp { pid, name: app_name(class, title, &executable), executable })
    }

    fn sway_nodes(node: &serde_json::Value, out: &mut Vec<(u32, String, bool)>) {
        if let Some(pid) = node.get("pid").and_then(|p| p.as_u64()) {
            let title = node.get("name").and_then(|n| n.as_str()).unwrap_or_default();
            let class = node
                .get("app_id")
                .and_then(|a| a.as_str())
                .or_else(|| node.pointer("/window_properties/class").and_then(|c| c.as_str()))
                .unwrap_or_default();
            let title = format!("{class}\u{1f}{title}");
            let focused = node.get("focused").and_then(|f| f.as_bool()).unwrap_or(false);
            out.push((pid as u32, title, focused));
        }
        for key in ["nodes", "floating_nodes"] {
            for child in node.get(key).and_then(|c| c.as_array()).into_iter().flatten() {
                sway_nodes(child, out);
            }
        }
    }

    fn windows() -> Option<Vec<(u32, String, bool)>> {
        match compositor()? {
            "hyprland" => {
                let focused = json("hyprctl", &["activewindow", "-j"])
                    .and_then(|active| active.get("pid").and_then(|p| p.as_u64()));
                let clients = json("hyprctl", &["clients", "-j"])?;
                Some(
                    clients
                        .as_array()?
                        .iter()
                        .filter_map(|client| {
                            let pid = client.get("pid")?.as_u64()?;
                            let title = client.get("title").and_then(|t| t.as_str()).unwrap_or_default();
                            let class = client.get("class").and_then(|c| c.as_str()).unwrap_or_default();
                            Some((pid as u32, format!("{class}\u{1f}{title}"), Some(pid) == focused))
                        })
                        .collect(),
                )
            }
            "x11" => x11::windows(),
            _ => {
                let tree = json("swaymsg", &["-t", "get_tree", "-r"])?;
                let mut out = Vec::new();
                sway_nodes(&tree, &mut out);
                Some(out)
            }
        }
    }

    fn gpu_users() -> Vec<u32> {
        let Ok(entries) = std::fs::read_dir("/proc") else {
            return Vec::new();
        };
        let uid = unsafe { libc::getuid() };
        entries
            .flatten()
            .filter_map(|entry| entry.file_name().to_str()?.parse::<u32>().ok())
            .filter(|pid| {
                use std::os::unix::fs::MetadataExt;
                std::fs::metadata(format!("/proc/{pid}")).is_ok_and(|meta| meta.uid() == uid)
            })
            .filter(|pid| {
                std::fs::read_dir(format!("/proc/{pid}/fd")).is_ok_and(|fds| {
                    fds.flatten().any(|fd| {
                        std::fs::read_link(fd.path()).is_ok_and(|target| {
                            let target = target.to_string_lossy();
                            target.starts_with("/dev/dri/") || target.starts_with("/dev/nvidia")
                        })
                    })
                })
            })
            .collect()
    }

    pub fn open_apps() -> Vec<OpenApp> {
        let mut seen = HashSet::new();
        let listed: Vec<OpenApp> = match (windows(), compositor()) {
            (Some(windows), Some("x11")) if wayland_session() => windows
                .iter()
                .filter_map(|(pid, title, _)| app(*pid, title))
                .chain(gpu_users().into_iter().filter_map(|pid| app(pid, "")))
                .collect(),
            (Some(windows), _) => windows.iter().filter_map(|(pid, title, _)| app(*pid, title)).collect(),
            (None, _) => gpu_users().into_iter().filter_map(|pid| app(pid, "")).collect(),
        };
        let mut apps: Vec<OpenApp> =
            listed.into_iter().filter(|app| seen.insert(app.executable.to_ascii_lowercase())).collect();
        apps.sort_by_key(|app| app.name.to_ascii_lowercase());
        apps
    }

    pub fn foreground_app() -> Option<OpenApp> {
        let (pid, title, _) = windows()?.into_iter().find(|(_, _, focused)| *focused)?;
        app(pid, &title)
    }

    pub fn foreground_known() -> bool {
        compositor().is_some_and(|kind| kind != "x11" || x11::windows().is_some())
    }

    #[cfg(test)]
    mod tests {
        #[test]
        #[ignore = "needs an X server with a window manager"]
        fn lists_x11_windows_with_their_owner() {
            let windows = super::x11::windows().expect("an X server");
            for (pid, title, focused) in &windows {
                println!("{pid} {focused} {}", title.replace('\u{1f}', " | "));
            }
            assert!(windows.iter().all(|(pid, _, _)| *pid > 0));
        }
    }

    pub fn running(executable: &str) -> Option<OpenApp> {
        let entries = std::fs::read_dir("/proc").ok()?;
        entries
            .flatten()
            .filter_map(|entry| entry.file_name().to_str()?.parse::<u32>().ok())
            .find(|pid| self::executable(*pid).is_some_and(|exe| exe.eq_ignore_ascii_case(executable)))
            .map(|pid| OpenApp { pid, executable: executable.to_string(), name: executable.to_string() })
            .filter(|_| !foreground_known())
    }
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
