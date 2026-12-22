use std::ffi::OsStr;
use std::path::Path;

use webkit2gtk::{HardwareAccelerationPolicy, SettingsExt, WebViewExt};

const NVIDIA_DRIVER_VERSION: &str = "/proc/driver/nvidia/version";
const DRM_DEVICES: &str = "/sys/class/drm";
const FIRST_DRIVER_WITHOUT_FENCE_LEAK: u32 = 590;
const KEEP_NVIDIA_ON_THE_GPU: [&str; 3] = [
    "WEBKIT_FORCE_DMABUF_RENDERER",
    "WEBKIT_DMABUF_RENDERER_FORCE_SHM",
    "WEBKIT_GST_DISABLE_GL_SINK",
];
const USER_OVERRIDES: [&str; 4] = [
    "WEBKIT_FORCE_DMABUF_RENDERER",
    "WEBKIT_DMABUF_RENDERER_FORCE_SHM",
    "WEBKIT_DISABLE_DMABUF_RENDERER",
    "WEBKIT_DISABLE_COMPOSITING_MODE",
];

pub fn nvidia_driver_branch(version_file: &str) -> Option<u32> {
    let line = version_file.lines().find(|line| line.starts_with("NVRM version:"))?;
    line.split_whitespace().find_map(|word| word.split_once('.')?.0.parse().ok())
}

pub fn can_force_gpu(driver_branch: u32, wayland: bool, render_drivers: &[String]) -> bool {
    driver_branch >= FIRST_DRIVER_WITHOUT_FENCE_LEAK
        && !wayland
        && render_drivers.iter().all(|driver| driver == "nvidia")
}

fn render_drivers() -> Vec<String> {
    let Ok(devices) = Path::new(DRM_DEVICES).read_dir() else {
        return Vec::new();
    };
    devices
        .flatten()
        .filter(|device| device.file_name().to_string_lossy().starts_with("renderD"))
        .filter_map(|device| std::fs::read_link(device.path().join("device/driver")).ok())
        .filter_map(|driver| Some(driver.file_name()?.to_string_lossy().into_owned()))
        .collect()
}

fn on_wayland() -> bool {
    std::env::var_os("GDK_BACKEND").as_deref() != Some(OsStr::new("x11"))
        && std::env::var_os("WAYLAND_DISPLAY").is_some_and(|display| !display.is_empty())
}

pub fn prepare() -> Option<String> {
    let branch = nvidia_driver_branch(&std::fs::read_to_string(NVIDIA_DRIVER_VERSION).ok()?)?;
    if USER_OVERRIDES.iter().any(|name| std::env::var_os(name).is_some())
        || !can_force_gpu(branch, on_wayland(), &render_drivers())
    {
        return None;
    }
    for name in KEEP_NVIDIA_ON_THE_GPU {
        std::env::set_var(name, "1");
    }
    Some(format!(
        "NVIDIA driver {branch}: WebKitGTK keeps drawing on the GPU, which Debian and Ubuntu builds turn off"
    ))
}

pub fn paints_on_cpu(webview: &webkit2gtk::WebView) -> bool {
    webview
        .settings()
        .is_some_and(|settings| settings.hardware_acceleration_policy() == HardwareAccelerationPolicy::Never)
}
