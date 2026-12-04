use anyhow::{anyhow, Context, Result};
use x11rb::connection::Connection;
use x11rb::protocol::randr::{self, ConnectionExt as _};
use x11rb::protocol::xproto::{AtomEnum, ConnectionExt as _, Window};

use super::screencast::Kind;

pub fn session() -> bool {
    match std::env::var("XDG_SESSION_TYPE").ok().as_deref() {
        Some("x11") => std::env::var_os("DISPLAY").is_some(),
        Some("wayland") => false,
        _ => std::env::var_os("WAYLAND_DISPLAY").is_none() && std::env::var_os("DISPLAY").is_some(),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Region {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

struct Output {
    name: String,
    edid: Vec<u8>,
    region: Region,
}

fn drm_edid(device: &str) -> Option<Vec<u8>> {
    std::fs::read_dir("/sys/class/drm").ok()?.flatten().find_map(|entry| {
        let name = entry.file_name().to_string_lossy().into_owned();
        let (card, connector) = name.split_once('-')?;
        (card.starts_with("card") && connector == device)
            .then(|| std::fs::read(entry.path().join("edid")).ok())
            .flatten()
            .filter(|edid| !edid.is_empty())
    })
}

fn outputs(conn: &impl Connection, root: Window) -> Result<Vec<Output>> {
    let edid_atom = conn.intern_atom(true, b"EDID")?.reply()?.atom;
    let resources = conn.randr_get_screen_resources_current(root)?.reply()?;
    let mut found = Vec::new();
    for output in resources.outputs {
        let info = conn.randr_get_output_info(output, resources.config_timestamp)?.reply()?;
        if info.crtc == 0 || info.connection != randr::Connection::CONNECTED {
            continue;
        }
        let crtc = conn.randr_get_crtc_info(info.crtc, resources.config_timestamp)?.reply()?;
        if crtc.width == 0 || crtc.height == 0 {
            continue;
        }
        let edid = if edid_atom == 0 {
            Vec::new()
        } else {
            conn.randr_get_output_property(output, edid_atom, AtomEnum::ANY, 0, 256, false, false)?
                .reply()
                .map(|reply| reply.data)
                .unwrap_or_default()
        };
        found.push(Output {
            name: String::from_utf8_lossy(&info.name).into_owned(),
            edid,
            region: Region { x: crtc.x.into(), y: crtc.y.into(), width: crtc.width.into(), height: crtc.height.into() },
        });
    }
    Ok(found)
}

fn pick(outputs: &[Output], device: &str, edid: Option<&[u8]>) -> Option<Region> {
    if let Some(edid) = edid {
        if let Some(output) = outputs.iter().find(|output| output.edid == edid) {
            return Some(output.region);
        }
    }
    if let Some(output) = outputs.iter().find(|output| output.name == device) {
        return Some(output.region);
    }
    match outputs {
        [only] => Some(only.region),
        _ => None,
    }
}

pub fn monitor_region(device: &str) -> Result<Option<Region>> {
    let (conn, screen) = x11rb::connect(None).context("could not reach the X server")?;
    let root = conn.setup().roots[screen].root;
    let outputs = outputs(&conn, root)?;
    let region = pick(&outputs, device, drm_edid(device).as_deref());
    if region.is_none() {
        log::warn!(
            "No X11 output matches the screen {device} among {:?}; recording the whole desktop",
            outputs.iter().map(|output| output.name.as_str()).collect::<Vec<_>>()
        );
    }
    Ok(region)
}

pub fn window_of(pid: u32) -> Result<Option<Window>> {
    let (conn, screen) = x11rb::connect(None).context("could not reach the X server")?;
    let root = conn.setup().roots[screen].root;
    let client_list = conn.intern_atom(false, b"_NET_CLIENT_LIST")?.reply()?.atom;
    let wm_pid = conn.intern_atom(false, b"_NET_WM_PID")?.reply()?.atom;
    let clients = conn.get_property(false, root, client_list, AtomEnum::WINDOW, 0, u32::MAX)?.reply()?;
    let mut best: Option<(u32, Window)> = None;
    for window in clients.value32().into_iter().flatten() {
        let owner = conn.get_property(false, window, wm_pid, AtomEnum::CARDINAL, 0, 1)?.reply()?;
        if owner.value32().and_then(|mut values| values.next()) != Some(pid) {
            continue;
        }
        let Ok(geometry) = conn.get_geometry(window)?.reply() else { continue };
        let area = u32::from(geometry.width) * u32::from(geometry.height);
        if best.is_none_or(|(largest, _)| area > largest) {
            best = Some((area, window));
        }
    }
    Ok(best.map(|(_, window)| window))
}

pub fn source(kind: Kind, key: &str, pid: Option<u32>) -> Result<String> {
    let display = std::env::var("DISPLAY").unwrap_or_else(|_| ":0".into());
    let base = format!("ximagesrc name=source display-name={display} use-damage=false show-pointer=true");
    let element = match kind {
        Kind::Monitor => match monitor_region(key)? {
            Some(region) => format!(
                "{base} startx={} starty={} endx={} endy={}",
                region.x.max(0),
                region.y.max(0),
                region.x.max(0) + region.width as i32 - 1,
                region.y.max(0) + region.height as i32 - 1
            ),
            None => base,
        },
        Kind::Window => {
            let pid = pid.ok_or_else(|| anyhow!("no process to find the window of"))?;
            let window = window_of(pid)?.ok_or_else(|| anyhow!("process {pid} has no window on the X server"))?;
            format!("{base} xid={window}")
        }
    };
    log::info!("Recording from the X server with {element}");
    Ok(format!("{element} ! video/x-raw,framerate=60/1"))
}

#[cfg(test)]
mod tests {
    use super::{pick, Output, Region};

    fn output(name: &str, edid: &[u8], x: i32) -> Output {
        Output { name: name.into(), edid: edid.to_vec(), region: Region { x, y: 0, width: 1920, height: 1080 } }
    }

    #[test]
    fn matches_outputs_by_edid_before_name() {
        let outputs = [output("DisplayPort-0", b"left", 0), output("HDMI-A-0", b"right", 1920)];
        assert_eq!(pick(&outputs, "HDMI-A-1", Some(b"right")).map(|r| r.x), Some(1920));
        assert_eq!(pick(&outputs, "DisplayPort-0", None).map(|r| r.x), Some(0));
        assert_eq!(pick(&outputs, "DP-3", Some(b"unknown")), None);
        assert_eq!(pick(&outputs[..1], "DP-3", None).map(|r| r.x), Some(0));
    }
}
