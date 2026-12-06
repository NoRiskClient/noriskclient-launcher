#![cfg(target_os = "linux")]

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use noriskclient_launcher_v3_lib::utils::clip_trigger::ClipAction;
use noriskclient_launcher_v3_lib::utils::hotkey_manager::{
    chord, command_for, key_of, portal_trigger, x11, Backend, Modifier,
};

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
