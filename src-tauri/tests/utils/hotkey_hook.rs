use noriskclient_launcher_v3_lib::utils::hotkey_hook::{choose, Binding, Modifiers};

fn mods(ctrl: bool, shift: bool, alt: bool) -> Modifiers {
    Modifiers { ctrl, shift, alt }
}

#[test]
fn the_save_key_works_while_sprinting_or_sneaking() {
    let save = Binding::parse("F8").unwrap();
    let toggle = Binding::parse("Alt+F8").unwrap();
    let bindings = [(save, 0), (toggle, 1)];

    assert_eq!(choose(&bindings, save.key, mods(false, false, false)), Some(0));
    assert_eq!(choose(&bindings, save.key, mods(true, false, false)), Some(0));
    assert_eq!(choose(&bindings, save.key, mods(false, true, false)), Some(0));
    assert_eq!(choose(&bindings, save.key, mods(true, true, false)), Some(0));
    assert_eq!(choose(&bindings, save.key, mods(false, false, true)), Some(1));
    assert_eq!(choose(&bindings, 0x41, mods(false, false, false)), None);
}

#[test]
fn the_more_specific_binding_wins_and_missing_modifiers_never_match() {
    let save = Binding::parse("F8").unwrap();
    let toggle = Binding::parse("Shift+F8").unwrap();
    let bindings = [(save, 0), (toggle, 1)];
    assert_eq!(choose(&bindings, save.key, mods(false, true, false)), Some(1));
    assert_eq!(choose(&bindings, save.key, mods(false, false, false)), Some(0));

    let only = [(Binding::parse("Ctrl+Shift+KeyC").unwrap(), 0)];
    assert_eq!(choose(&only, 0x43, mods(true, false, false)), None);
    assert_eq!(choose(&only, 0x43, mods(true, true, true)), Some(0));
}

#[test]
fn letters_and_function_keys_parse() {
    assert_eq!(Binding::parse("KeyJ").unwrap().key, 0x4A);
    assert_eq!(Binding::parse("F8").unwrap().key, 0x77);
    assert_eq!(Binding::parse("F1").unwrap().key, 0x70);
    assert_eq!(Binding::parse("Digit5").unwrap().key, 0x35);
    assert_eq!(Binding::parse("Space").unwrap().key, 0x20);
}

#[test]
fn modifiers_are_read_off_the_front() {
    let b = Binding::parse("Ctrl+Shift+KeyA").unwrap();
    assert_eq!(b.key, 0x41);
    assert!(b.ctrl && b.shift && !b.alt);

    let plain = Binding::parse("F8").unwrap();
    assert!(!plain.ctrl && !plain.shift && !plain.alt);
}

#[test]
fn every_key_the_settings_screen_can_record_is_bindable() {
    let codes = [
        "Insert", "Delete", "Home", "End", "PageUp", "PageDown", "ArrowUp", "ArrowDown",
        "ArrowLeft", "ArrowRight", "Pause", "ScrollLock", "PrintScreen", "CapsLock",
        "NumLock", "Numpad0", "Numpad9", "NumpadEnter", "NumpadAdd", "NumpadSubtract",
        "NumpadMultiply", "NumpadDivide", "NumpadDecimal", "Tab", "Backspace", "Enter",
        "Backquote", "Minus", "Equal", "BracketLeft", "BracketRight", "Backslash",
        "Semicolon", "Quote", "Comma", "Period", "Slash", "IntlBackslash",
        "MouseMiddle", "MouseX1", "MouseX2",
    ];

    let missing: Vec<&str> = codes
        .into_iter()
        .filter(|code| Binding::parse(code).is_none())
        .collect();

    assert!(missing.is_empty(), "these cannot be bound: {missing:?}");
}

#[test]
fn an_unknown_key_is_rejected_rather_than_guessed() {
    assert!(Binding::parse("Fnord").is_none());
    assert!(Binding::parse("").is_none());
    assert!(Binding::parse("Ctrl+").is_none());
}

#[test]
fn a_key_that_windows_has_no_name_for_is_still_bindable() {
    let b = Binding::parse("Super+KeyK").unwrap();
    assert_eq!(b.key, 0x4B);
    assert!(!b.ctrl && !b.shift && !b.alt);
}
