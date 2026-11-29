use noriskclient_launcher_v3_lib::state::config_state::LauncherConfig;

#[test]
fn closing_quits_the_launcher_unless_someone_chose_the_tray() {
    assert!(!LauncherConfig::default().close_to_tray);
}

#[test]
fn a_config_saved_before_the_tray_option_still_closes_for_real() {
    let mut saved = serde_json::to_value(LauncherConfig::default()).unwrap();
    saved.as_object_mut().unwrap().remove("close_to_tray");

    let loaded: LauncherConfig = serde_json::from_value(saved).unwrap();

    assert!(!loaded.close_to_tray);
}

fn migrated_config(legacy_args: serde_json::Value) -> LauncherConfig {
    let mut saved = serde_json::to_value(LauncherConfig::default()).unwrap();
    saved["global_custom_jvm_args"] = legacy_args;
    let mut config: LauncherConfig = serde_json::from_value(saved).unwrap();
    config.migrate_legacy_jvm_args();
    config
}

#[test]
fn old_global_jvm_args_become_enabled_global_args() {
    let config = migrated_config(serde_json::json!("-XX:+UseZGC"));

    assert!(config.use_global_jvm_args);
    assert_eq!(config.enabled_global_jvm_args(), Some("-XX:+UseZGC"));
    assert!(serde_json::to_value(&config).unwrap().get("global_custom_jvm_args").is_none());
}

#[test]
fn old_empty_global_jvm_args_stay_switched_off() {
    let config = migrated_config(serde_json::Value::Null);

    assert!(!config.use_global_jvm_args);
    assert_eq!(config.enabled_global_jvm_args(), None);
}

mod upgrade {
    use noriskclient_launcher_v3_lib::state::config_state::{LauncherConfig, CONFIG_CURRENT_VERSION};

    fn config(version: u32, save: &str, toggle: &str) -> LauncherConfig {
        let mut config = LauncherConfig::default();
        config.version = version;
        config.clips.hotkey_save = save.into();
        config.clips.hotkey_toggle = toggle.into();
        config
    }

    #[test]
    fn version_one_moves_the_old_default_pause_key_off_shift() {
        let mut config = config(1, "F8", "Shift+F8");
        assert!(config.upgrade());
        assert_eq!(config.clips.hotkey_toggle, "Alt+F8");
        assert_eq!(config.version, CONFIG_CURRENT_VERSION);
    }

    #[test]
    fn an_upgraded_config_is_left_alone() {
        let mut config = config(CONFIG_CURRENT_VERSION, "F8", "Shift+F8");
        assert!(!config.upgrade(), "a key chosen after the upgrade stays");
        assert_eq!(config.clips.hotkey_toggle, "Shift+F8");
    }

    #[test]
    fn a_config_without_a_version_is_upgraded_from_the_first_one() {
        let mut config: LauncherConfig =
            serde_json::from_str(r#"{"clips":{"hotkey_save":"F8","hotkey_toggle":"Shift+F8"}}"#).unwrap();
        assert_eq!(config.version, 1);
        assert!(config.upgrade());
        assert_eq!(config.clips.hotkey_toggle, "Alt+F8");
    }

    #[test]
    fn hand_picked_keys_are_left_alone() {
        let mut config_a = config(1, "F9", "Shift+F8");
        assert!(config_a.upgrade());
        assert_eq!(config_a.clips.hotkey_toggle, "Shift+F8");

        let mut config_b = config(1, "F8", "F10");
        config_b.upgrade();
        assert_eq!(config_b.clips.hotkey_toggle, "F10");
    }
}
