use noriskclient_launcher_v3_lib::state::config_state::ClipConfig;
use noriskclient_launcher_v3_lib::utils::hotkey_hook::Binding;
use noriskclient_launcher_v3_lib::utils::hotkey_manager::Registration;

#[test]
fn the_default_bindings_parse() {
    let config = ClipConfig::default();
    assert!(
        Binding::parse(&config.hotkey_save).is_some(),
        "default save hotkey '{}' does not parse",
        config.hotkey_save
    );
    assert!(
        Binding::parse(&config.hotkey_toggle).is_some(),
        "default toggle hotkey '{}' does not parse",
        config.hotkey_toggle
    );
}

#[test]
fn tauri_style_bindings_are_not_silently_accepted() {
    assert_eq!(
        Binding::parse("CommandOrControl+Shift+C"),
        None,
        "a bare letter is not a code the hook knows"
    );
}

fn registration_for(config: &ClipConfig) -> Registration {
    Registration {
        enabled: config.enabled,
        save: config.hotkey_save.clone(),
        toggle: config.hotkey_toggle.clone(),
        live: vec![config.hotkey_save.clone()],
    }
}

#[test]
fn unchanged_bindings_are_recognised() {
    let config = ClipConfig {
        enabled: true,
        ..ClipConfig::default()
    };
    assert!(registration_for(&config).matches(&config));

    let elsewhere = ClipConfig {
        bitrate_kbps: 50_000,
        pre_roll_seconds: 60,
        capture_audio: false,
        ..config.clone()
    };
    assert!(registration_for(&config).matches(&elsewhere));
}

#[test]
fn a_changed_key_is_not_mistaken_for_the_old_one() {
    let config = ClipConfig {
        enabled: true,
        ..ClipConfig::default()
    };
    let existing = registration_for(&config);

    for changed in [
        ClipConfig {
            hotkey_save: "F9".into(),
            ..config.clone()
        },
        ClipConfig {
            hotkey_toggle: "Ctrl+F8".into(),
            ..config.clone()
        },
        ClipConfig {
            enabled: false,
            ..config.clone()
        },
    ] {
        assert!(
            !existing.matches(&changed),
            "{changed:?} should not count as unchanged"
        );
    }
}
