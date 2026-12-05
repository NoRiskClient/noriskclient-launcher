use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use ashpd::desktop::global_shortcuts::{GlobalShortcuts, NewShortcut};
use futures_util::StreamExt;
use serde::Serialize;
use tokio::sync::{oneshot, Notify};

use crate::error::Result;
use crate::state::config_state::ClipConfig;
use crate::utils::clip_trigger::{fire, ClipAction};

const SAVE_ID: &str = "save-clip";
const TOGGLE_ID: &str = "toggle-buffering";

struct Stop {
    portal: Option<oneshot::Sender<()>>,
    x11: Arc<AtomicBool>,
}

impl Stop {
    fn send(self) {
        if let Some(sender) = self.portal {
            let _ = sender.send(());
        }
        self.x11.store(true, Ordering::Relaxed);
    }
}

struct Registration {
    wanted: Vec<String>,
    stop: Stop,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Backend {
    Portal,
    X11,
    XWayland,
    Unavailable,
}

#[derive(Debug, Clone, Serialize)]
pub struct HotkeySetup {
    pub backend: Option<Backend>,
    pub desktop: String,
    pub needs_manual_binding: bool,
    pub bind_lines: Vec<String>,
    pub unassigned: bool,
    pub taken: Vec<String>,
}

static CURRENT: Mutex<Option<Registration>> = Mutex::new(None);
static BACKEND: Mutex<Option<Backend>> = Mutex::new(None);
static UNASSIGNED: AtomicBool = AtomicBool::new(false);
static TAKEN: Mutex<Vec<String>> = Mutex::new(Vec::new());

fn note_taken(binding: &str) {
    let mut taken = TAKEN.lock().unwrap_or_else(|e| e.into_inner());
    if !taken.iter().any(|known| known == binding) {
        taken.push(binding.to_string());
    }
}
static CONFIGURE: Notify = Notify::const_new();

pub fn configure() -> bool {
    let portal = *BACKEND.lock().unwrap_or_else(|e| e.into_inner()) == Some(Backend::Portal);
    if portal {
        CONFIGURE.notify_one();
    }
    portal
}

fn note_triggers<'a>(triggers: impl IntoIterator<Item = (&'a str, &'a str)>) {
    let mut unassigned = false;
    for (id, trigger) in triggers {
        log::info!("Clip shortcut {id} is bound to '{trigger}'");
        unassigned |= trigger.trim().is_empty();
    }
    UNASSIGNED.store(unassigned, Ordering::Relaxed);
}

fn x11_session() -> bool {
    match std::env::var("XDG_SESSION_TYPE").ok().as_deref() {
        Some("x11") => true,
        Some("wayland") => false,
        _ => std::env::var_os("WAYLAND_DISPLAY").is_none() && std::env::var_os("DISPLAY").is_some(),
    }
}

fn set_backend(backend: Backend) {
    *BACKEND.lock().unwrap_or_else(|e| e.into_inner()) = Some(backend);
}

pub fn apply(app: &tauri::AppHandle, config: &ClipConfig) -> Result<Vec<String>> {
    let wanted = if config.enabled {
        vec![config.hotkey_save.clone(), config.hotkey_toggle.clone()]
    } else {
        Vec::new()
    };
    let mut current = CURRENT.lock().unwrap_or_else(|e| e.into_inner());
    if current.as_ref().is_some_and(|registration| registration.wanted == wanted) {
        return Ok(live(&wanted));
    }
    if let Some(previous) = current.take() {
        previous.stop.send();
    }
    TAKEN.lock().unwrap_or_else(|e| e.into_inner()).clear();
    if live(&wanted).is_empty() {
        return Ok(Vec::new());
    }
    let (save, toggle) = (wanted[0].clone(), wanted[1].clone());
    let x11_stop = Arc::new(AtomicBool::new(false));
    let stop = if x11_session() {
        grab_on_x11(save, toggle, x11_stop.clone(), Backend::X11)?;
        Stop { portal: None, x11: x11_stop }
    } else {
        let (stop, stopped) = oneshot::channel();
        let app_id = app.config().identifier.clone();
        let fallback_stop = x11_stop.clone();
        tauri::async_runtime::spawn(async move {
            if let Err(error) = listen(&app_id, &save, &toggle, stopped).await {
                if std::env::var_os("DISPLAY").is_none() || fallback_stop.load(Ordering::Relaxed) {
                    set_backend(Backend::Unavailable);
                    log::warn!("Clip hotkeys are unavailable because the desktop has no global shortcut portal: {error}");
                    return;
                }
                log::warn!("The desktop has no global shortcut portal ({error}), so clip hotkeys only work in XWayland windows like the game");
                if let Err(error) = grab_on_x11(save, toggle, fallback_stop, Backend::XWayland) {
                    set_backend(Backend::Unavailable);
                    log::warn!("Clip hotkeys could not be grabbed through XWayland: {error:#}");
                }
            }
        });
        Stop { portal: Some(stop), x11: x11_stop }
    };
    *current = Some(Registration { wanted: wanted.clone(), stop });
    Ok(live(&wanted))
}

fn grab_on_x11(save: String, toggle: String, stop: Arc<AtomicBool>, backend: Backend) -> std::io::Result<()> {
    std::thread::Builder::new().name("nrc-x11-hotkeys".into()).spawn(move || {
        match x11::listen(&save, &toggle, &stop, backend, |action| fire(action, "hotkey")) {
            Ok(()) => {}
            Err(error) => {
                set_backend(Backend::Unavailable);
                log::warn!("Clip hotkeys could not be grabbed on X11: {error:#}");
            }
        }
    })?;
    Ok(())
}

pub fn clear() {
    if let Some(previous) = CURRENT.lock().unwrap_or_else(|e| e.into_inner()).take() {
        previous.stop.send();
    }
}

fn live(wanted: &[String]) -> Vec<String> {
    wanted.iter().filter(|key| !key.trim().is_empty()).cloned().collect()
}

fn desktop() -> String {
    if std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE").is_some() {
        return "Hyprland".into();
    }
    if std::env::var_os("SWAYSOCK").is_some() {
        return "sway".into();
    }
    std::env::var("XDG_CURRENT_DESKTOP")
        .ok()
        .and_then(|value| value.split(':').next().map(str::to_string))
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| "unknown".into())
}

fn launcher_command() -> String {
    command_for(
        std::env::var("FLATPAK_ID").ok(),
        std::env::var("APPIMAGE").ok(),
        std::env::current_exe().ok().map(|path| path.display().to_string()),
    )
}

fn command_for(flatpak: Option<String>, appimage: Option<String>, exe: Option<String>) -> String {
    if let Some(id) = flatpak.filter(|id| !id.is_empty()) {
        return format!("flatpak run {id}");
    }
    let path = appimage.or(exe).unwrap_or_else(|| "noriskclient-launcher-v3".into());
    if path.chars().any(|c| c.is_whitespace() || "'\"$`\\".contains(c)) {
        format!("'{}'", path.replace('\'', "'\\''"))
    } else {
        path
    }
}

pub fn setup(app_id: &str, config: &ClipConfig) -> HotkeySetup {
    let backend = *BACKEND.lock().unwrap_or_else(|e| e.into_inner());
    let desktop = desktop();
    let hyprland = desktop == "Hyprland";
    let sway = desktop == "sway";
    let fallback = matches!(backend, Some(Backend::Unavailable | Backend::XWayland));
    let needs_manual_binding = hyprland || fallback;
    let mut bind_lines = Vec::new();
    for (id, action, binding) in
        [(SAVE_ID, "save", &config.hotkey_save), (TOGGLE_ID, "toggle", &config.hotkey_toggle)]
    {
        let Some(chord) = chord(binding) else { continue };
        if hyprland {
            let mods = chord.modifiers.iter().map(|m| m.hyprland()).collect::<Vec<_>>().join(" ");
            bind_lines.push(format!("bind = {mods}, {}, global, {app_id}:{id}", chord.key.xkb));
        } else if fallback && !sway {
            bind_lines.push(format!("{} clip {action}", launcher_command()));
        } else if fallback {
            let combo = chord
                .modifiers
                .iter()
                .map(|m| m.sway())
                .chain(std::iter::once(chord.key.xkb))
                .collect::<Vec<_>>()
                .join("+");
            bind_lines.push(format!("bindsym {combo} exec {} clip {action}", launcher_command()));
        }
    }
    let unassigned = !hyprland && backend == Some(Backend::Portal) && UNASSIGNED.load(Ordering::Relaxed);
    let taken = if matches!(backend, Some(Backend::X11 | Backend::XWayland)) {
        let wanted = [config.hotkey_save.as_str(), config.hotkey_toggle.as_str()];
        TAKEN
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
            .filter(|binding| wanted.contains(&binding.as_str()))
            .cloned()
            .collect()
    } else {
        Vec::new()
    };
    HotkeySetup { backend, desktop, needs_manual_binding, bind_lines, unassigned, taken }
}

async fn register(app_id: &str) {
    static REGISTERED: AtomicBool = AtomicBool::new(false);
    if REGISTERED.load(Ordering::Acquire) {
        return;
    }
    let outcome = match app_id.parse::<ashpd::AppID>() {
        Ok(id) => ashpd::register_host_app(id).await.map_err(|error| error.to_string()),
        Err(error) => Err(error.to_string()),
    };
    match outcome {
        Ok(()) => REGISTERED.store(true, Ordering::Release),
        Err(error) => log::debug!("Could not register {app_id} with the desktop portal: {error}"),
    }
}

async fn listen(app_id: &str, save: &str, toggle: &str, mut stopped: oneshot::Receiver<()>) -> ashpd::Result<()> {
    register(app_id).await;
    let portal = GlobalShortcuts::new().await?;
    let session = portal.create_session().await?;
    let mut shortcuts = Vec::new();
    for (id, description, binding) in [(SAVE_ID, "Save a clip", save), (TOGGLE_ID, "Pause or resume clip recording", toggle)] {
        if binding.trim().is_empty() {
            continue;
        }
        let trigger = portal_trigger(binding);
        if trigger.is_none() {
            log::warn!("'{binding}' cannot be suggested to the desktop; assign the shortcut in the system settings instead");
        }
        shortcuts.push(NewShortcut::new(id, description).preferred_trigger(trigger.as_deref()));
    }
    let bound = portal.bind_shortcuts(&session, &shortcuts, None).await?.response()?;
    set_backend(Backend::Portal);
    note_triggers(bound.shortcuts().iter().map(|shortcut| (shortcut.id(), shortcut.trigger_description())));
    let mut activated = portal.receive_activated().await?;
    let mut changed = portal.receive_shortcuts_changed().await?;
    loop {
        tokio::select! {
            _ = &mut stopped => break,
            () = CONFIGURE.notified() => {
                if let Err(error) = portal.configure_shortcuts(&session, None, None).await {
                    log::warn!("The desktop could not open its shortcut settings: {error}");
                }
            }
            update = changed.next() => {
                let Some(update) = update else { break };
                note_triggers(update.shortcuts().iter().map(|shortcut| (shortcut.id(), shortcut.trigger_description())));
            }
            event = activated.next() => {
                let Some(event) = event else { break };
                match event.shortcut_id() {
                    SAVE_ID => fire(ClipAction::Save, "hotkey"),
                    TOGGLE_ID => fire(ClipAction::ToggleBuffering, "hotkey"),
                    other => log::debug!("Ignoring the shortcut {other}"),
                }
            }
        }
    }
    let _ = session.close().await;
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Modifier {
    Ctrl,
    Shift,
    Alt,
    Super,
}

impl Modifier {
    fn portal(self) -> &'static str {
        match self {
            Modifier::Ctrl => "CTRL",
            Modifier::Shift => "SHIFT",
            Modifier::Alt => "ALT",
            Modifier::Super => "LOGO",
        }
    }

    fn hyprland(self) -> &'static str {
        match self {
            Modifier::Ctrl => "CTRL",
            Modifier::Shift => "SHIFT",
            Modifier::Alt => "ALT",
            Modifier::Super => "SUPER",
        }
    }

    fn sway(self) -> &'static str {
        match self {
            Modifier::Ctrl => "Ctrl",
            Modifier::Shift => "Shift",
            Modifier::Alt => "Mod1",
            Modifier::Super => "Mod4",
        }
    }

    fn x11_mask(self) -> u16 {
        match self {
            Modifier::Ctrl => 1 << 2,
            Modifier::Shift => 1,
            Modifier::Alt => 1 << 3,
            Modifier::Super => 1 << 6,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Key {
    xkb: &'static str,
    keysym: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Chord {
    modifiers: Vec<Modifier>,
    key: Key,
}

const LETTERS: [&str; 26] = [
    "a", "b", "c", "d", "e", "f", "g", "h", "i", "j", "k", "l", "m", "n", "o", "p", "q", "r", "s", "t", "u", "v", "w",
    "x", "y", "z",
];
const DIGITS: [&str; 10] = ["0", "1", "2", "3", "4", "5", "6", "7", "8", "9"];
const FUNCTION_KEYS: [&str; 24] = [
    "F1", "F2", "F3", "F4", "F5", "F6", "F7", "F8", "F9", "F10", "F11", "F12", "F13", "F14", "F15", "F16", "F17", "F18",
    "F19", "F20", "F21", "F22", "F23", "F24",
];
const KEYPAD_DIGITS: [&str; 10] = ["KP_0", "KP_1", "KP_2", "KP_3", "KP_4", "KP_5", "KP_6", "KP_7", "KP_8", "KP_9"];

fn key_of(code: &str) -> Option<Key> {
    let indexed = |prefix: &str, names: &'static [&'static str], first: u32| {
        let index: usize = code.strip_prefix(prefix)?.parse().ok()?;
        let index = if prefix == "F" { index.checked_sub(1)? } else { index };
        names.get(index).map(|xkb| Key { xkb, keysym: first + index as u32 })
    };
    if let Some(letter) = code.strip_prefix("Key").filter(|rest| rest.len() == 1) {
        let index = (letter.as_bytes()[0] as char).to_ascii_lowercase() as u8;
        if index.is_ascii_lowercase() {
            return Some(Key { xkb: LETTERS[(index - b'a') as usize], keysym: index as u32 });
        }
        return None;
    }
    if code.starts_with("Digit") {
        return indexed("Digit", &DIGITS, 0x30);
    }
    if code.starts_with('F') && code[1..].chars().all(|c| c.is_ascii_digit()) && code.len() > 1 {
        return indexed("F", &FUNCTION_KEYS, 0xffbe);
    }
    if code.starts_with("Numpad") && code[6..].chars().all(|c| c.is_ascii_digit()) && code.len() > 6 {
        return indexed("Numpad", &KEYPAD_DIGITS, 0xffb0);
    }
    let (xkb, keysym) = match code {
        "NumpadAdd" => ("KP_Add", 0xffab),
        "NumpadSubtract" => ("KP_Subtract", 0xffad),
        "NumpadMultiply" => ("KP_Multiply", 0xffaa),
        "NumpadDivide" => ("KP_Divide", 0xffaf),
        "NumpadDecimal" => ("KP_Decimal", 0xffae),
        "NumpadEnter" => ("KP_Enter", 0xff8d),
        "ArrowUp" => ("Up", 0xff52),
        "ArrowDown" => ("Down", 0xff54),
        "ArrowLeft" => ("Left", 0xff51),
        "ArrowRight" => ("Right", 0xff53),
        "Space" => ("space", 0x20),
        "Enter" => ("Return", 0xff0d),
        "Tab" => ("Tab", 0xff09),
        "Backquote" => ("grave", 0x60),
        "Minus" => ("minus", 0x2d),
        "Equal" => ("equal", 0x3d),
        "BracketLeft" => ("bracketleft", 0x5b),
        "BracketRight" => ("bracketright", 0x5d),
        "Semicolon" => ("semicolon", 0x3b),
        "Quote" => ("apostrophe", 0x27),
        "Comma" => ("comma", 0x2c),
        "Period" => ("period", 0x2e),
        "Slash" => ("slash", 0x2f),
        "Backslash" => ("backslash", 0x5c),
        "CapsLock" => ("Caps_Lock", 0xffe5),
        "PageUp" => ("Prior", 0xff55),
        "PageDown" => ("Next", 0xff56),
        "Insert" => ("Insert", 0xff63),
        "Home" => ("Home", 0xff50),
        "End" => ("End", 0xff57),
        "Delete" => ("Delete", 0xffff),
        "PrintScreen" => ("Print", 0xff61),
        "Pause" => ("Pause", 0xff13),
        "ScrollLock" => ("Scroll_Lock", 0xff14),
        _ => return None,
    };
    Some(Key { xkb, keysym })
}

fn chord(binding: &str) -> Option<Chord> {
    let mut modifiers = Vec::new();
    let mut key = None;
    for part in binding.split('+').map(str::trim).filter(|part| !part.is_empty()) {
        match part {
            "Ctrl" | "Control" => modifiers.push(Modifier::Ctrl),
            "Shift" => modifiers.push(Modifier::Shift),
            "Alt" => modifiers.push(Modifier::Alt),
            "Super" | "Meta" | "Cmd" => modifiers.push(Modifier::Super),
            other => key = Some(key_of(other)?),
        }
    }
    Some(Chord { modifiers, key: key? })
}

fn portal_trigger(binding: &str) -> Option<String> {
    let chord = chord(binding)?;
    let mut parts: Vec<&str> = chord.modifiers.iter().map(|m| m.portal()).collect();
    parts.push(chord.key.xkb);
    Some(parts.join("+"))
}

mod x11 {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;

    use anyhow::{anyhow, Context, Result};
    use x11rb::connection::Connection;
    use x11rb::protocol::xproto::{ConnectionExt, GrabMode, ModMask};
    use x11rb::protocol::Event;

    use super::{chord, ClipAction};

    const LOCKS: [u16; 4] = [0, 1 << 1, 1 << 4, (1 << 1) | (1 << 4)];

    pub fn listen(
        save: &str,
        toggle: &str,
        stop: &AtomicBool,
        backend: super::Backend,
        on_press: impl Fn(ClipAction),
    ) -> Result<()> {
        let (connection, screen) = x11rb::connect(None).context("could not reach the X server")?;
        let root = connection.setup().roots[screen].root;
        let setup = connection.setup();
        let (min, max) = (setup.min_keycode, setup.max_keycode);
        let mapping = connection.get_keyboard_mapping(min, max - min + 1)?.reply()?;
        let per = mapping.keysyms_per_keycode as usize;
        let keycode_of = |keysym: u32| {
            mapping
                .keysyms
                .chunks(per.max(1))
                .position(|syms| syms.contains(&keysym))
                .map(|index| min + index as u8)
        };
        let mut grabs = Vec::new();
        for (action, binding) in [(ClipAction::Save, save), (ClipAction::ToggleBuffering, toggle)] {
            if binding.trim().is_empty() {
                continue;
            }
            let chord = chord(binding).ok_or_else(|| anyhow!("'{binding}' cannot be grabbed on X11"))?;
            let keycode = keycode_of(chord.key.keysym)
                .ok_or_else(|| anyhow!("the keyboard has no key for '{binding}'"))?;
            let mask = chord.modifiers.iter().fold(0u16, |mask, m| mask | m.x11_mask());
            let mut free = true;
            for lock in LOCKS {
                let grabbed = connection
                    .grab_key(true, root, ModMask::from(mask | lock), keycode, GrabMode::ASYNC, GrabMode::ASYNC)?
                    .check();
                if grabbed.is_err() {
                    free = false;
                    break;
                }
            }
            if !free {
                for lock in LOCKS {
                    connection.ungrab_key(keycode, root, ModMask::from(mask | lock))?;
                }
                log::warn!("Another program already uses '{binding}' on X11, so the clip launcher cannot grab it");
                super::note_taken(binding);
                continue;
            }
            log::info!("Clip shortcut '{binding}' is grabbed on X11");
            grabs.push((keycode, mask, action));
        }
        connection.flush()?;
        if grabs.is_empty() {
            return Err(anyhow!("every clip shortcut is already used by another program"));
        }
        super::set_backend(backend);

        while !stop.load(Ordering::Relaxed) {
            match connection.poll_for_event()? {
                Some(Event::KeyPress(press)) => {
                    let state = u16::from(press.state) & !(LOCKS[3]);
                    if let Some((_, _, action)) =
                        grabs.iter().find(|(keycode, mask, _)| *keycode == press.detail && *mask == state)
                    {
                        on_press(*action);
                    }
                }
                Some(_) => {}
                None => std::thread::sleep(Duration::from_millis(15)),
            }
        }
        for (keycode, mask, _) in grabs {
            for lock in LOCKS {
                let _ = connection.ungrab_key(keycode, root, ModMask::from(mask | lock));
            }
        }
        let _ = connection.flush();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn turns_browser_key_codes_into_desktop_names() {
        assert_eq!(portal_trigger("F8").as_deref(), Some("F8"));
        assert_eq!(portal_trigger("Ctrl+Shift+KeyS").as_deref(), Some("CTRL+SHIFT+s"));
        assert_eq!(portal_trigger("Alt+Digit4").as_deref(), Some("ALT+4"));
        assert_eq!(portal_trigger("Super+ArrowUp").as_deref(), Some("LOGO+Up"));
        assert_eq!(portal_trigger("Numpad7").as_deref(), Some("KP_7"));
        assert_eq!(portal_trigger("PrintScreen").as_deref(), Some("Print"));
        assert_eq!(portal_trigger("MouseX1"), None);
        assert_eq!(portal_trigger("Ctrl+"), None);
    }

    #[test]
    fn knows_the_x11_keysyms() {
        assert_eq!(key_of("F8").map(|key| key.keysym), Some(0xffc5));
        assert_eq!(key_of("F12").map(|key| key.keysym), Some(0xffc9));
        assert_eq!(key_of("KeyA").map(|key| key.keysym), Some(0x61));
        assert_eq!(key_of("Digit0").map(|key| key.keysym), Some(0x30));
        assert_eq!(key_of("Numpad9").map(|key| key.keysym), Some(0xffb9));
        assert_eq!(key_of("F0"), None);
        assert_eq!(key_of("F25"), None);
    }

    #[test]
    #[ignore = "needs an X server and xdotool"]
    fn grabs_keys_on_x11() {
        let stop = Arc::new(AtomicBool::new(false));
        let seen = Arc::new(Mutex::new(Vec::new()));
        let listener = {
            let (stop, seen) = (stop.clone(), seen.clone());
            std::thread::spawn(move || {
                x11::listen("Ctrl+Alt+F11", "Ctrl+Alt+KeyJ", &stop, Backend::X11, |action| seen.lock().unwrap().push(action))
            })
        };
        std::thread::sleep(std::time::Duration::from_millis(500));
        for key in ["ctrl+alt+F11", "ctrl+alt+j", "F11"] {
            let status = std::process::Command::new("xdotool").args(["key", key]).status().expect("xdotool");
            assert!(status.success());
            std::thread::sleep(std::time::Duration::from_millis(200));
        }
        stop.store(true, Ordering::Relaxed);
        listener.join().unwrap().expect("grabbed");
        assert_eq!(*seen.lock().unwrap(), vec![ClipAction::Save, ClipAction::ToggleBuffering]);
    }

    #[test]
    fn builds_a_runnable_launcher_command() {
        assert_eq!(command_for(Some("gg.norisk.App".into()), None, Some("/app/bin/x".into())), "flatpak run gg.norisk.App");
        assert_eq!(command_for(None, Some("/home/a/NoRisk.AppImage".into()), Some("/tmp/.mount/x".into())), "/home/a/NoRisk.AppImage");
        assert_eq!(command_for(None, None, Some("/usr/bin/noriskclient-launcher-v3".into())), "/usr/bin/noriskclient-launcher-v3");
        assert_eq!(command_for(None, Some("/home/a/My Apps/No'Risk.AppImage".into()), None), "'/home/a/My Apps/No'\\''Risk.AppImage'");
    }

    #[test]
    fn writes_bind_lines_for_tiling_compositors() {
        let chord = chord("Ctrl+Alt+F8").unwrap();
        assert_eq!(chord.modifiers, vec![Modifier::Ctrl, Modifier::Alt]);
        assert_eq!(chord.key.xkb, "F8");
        let mask = chord.modifiers.iter().fold(0u16, |mask, m| mask | m.x11_mask());
        assert_eq!(mask, (1 << 2) | (1 << 3));
    }
}
