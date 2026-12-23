use noriskclient_launcher_v3_lib::state::config_state::{LauncherConfig, StreamerMode};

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

#[test]
fn streamer_mode_starts_on_auto_also_for_configs_saved_before_it_existed() {
    assert_eq!(LauncherConfig::default().streamer_mode, StreamerMode::Auto);

    let mut saved = serde_json::to_value(LauncherConfig::default()).unwrap();
    saved.as_object_mut().unwrap().remove("streamer_mode");
    let loaded: LauncherConfig = serde_json::from_value(saved).unwrap();

    assert_eq!(loaded.streamer_mode, StreamerMode::Auto);
}

#[test]
fn streamer_mode_round_trips_as_the_names_the_frontend_uses() {
    for (mode, name) in [(StreamerMode::Off, "off"), (StreamerMode::Auto, "auto"), (StreamerMode::Always, "always")] {
        let mut config = LauncherConfig::default();
        config.streamer_mode = mode;
        let saved = serde_json::to_value(&config).unwrap();
        assert_eq!(saved["streamer_mode"], name);
        assert_eq!(serde_json::from_value::<LauncherConfig>(saved).unwrap().streamer_mode, mode);
    }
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

mod other_game {
    use noriskclient_launcher_v3_lib::state::config_state::*;

    fn chosen(executable: &str) -> ClipConfig {
        ClipConfig {
            other_game: Some(OtherGame {
                executable: executable.to_string(),
                name: "Rocket League".into(),
            }),
            ..ClipConfig::default()
        }
    }

    #[test]
    fn nothing_is_recorded_until_something_is_chosen() {
        assert!(ClipConfig::default().other_game.is_none());
        assert!(!ClipConfig::default().records("rocketleague.exe"));
    }

    #[test]
    fn the_chosen_program_is_recorded() {
        assert!(chosen("rocketleague.exe").records("rocketleague.exe"));
    }

    #[test]
    fn nothing_else_is() {
        let clips = chosen("rocketleague.exe");
        for other in ["windowsterminal.exe", "chatterino.exe", "chrome.exe"] {
            assert!(!clips.records(other), "{other} must not be recorded");
        }
    }

    #[test]
    fn an_executable_is_matched_whatever_its_case() {
        let clips = chosen("RocketLeague.exe");
        assert!(clips.records("rocketleague.exe"));
        assert!(clips.records("ROCKETLEAGUE.EXE"));
    }
}

mod clip_quality_tests {
    use noriskclient_launcher_v3_lib::state::config_state::*;
    use std::path::PathBuf;

    const CUSTOM_RESOLUTIONS: [(u32, u32); 4] = [(640, 360), (854, 480), (1280, 720), (1920, 1080)];
    const CUSTOM_FPS: [u32; 5] = [24, 30, 60, 120, 144];
    const CUSTOM_BITRATES_KBPS: [u32; 11] = [
        3_000, 5_000, 7_000, 10_000, 15_000, 20_000, 25_000, 30_000, 50_000, 70_000, 100_000,
    ];

    #[test]
    fn presets_resolve_to_the_advertised_numbers() {
        let cases = [
            (QualityPreset::Low, 640, 360, 24, 2_000),
            (QualityPreset::Standard, 1280, 720, 60, 7_000),
            (QualityPreset::High, 1920, 1080, 60, 12_000),
        ];

        for (preset, width, height, fps, bitrate_kbps) in cases {
            let config = ClipConfig {
                quality: Some(preset),
                width: 7,
                height: 7,
                fps: 7,
                bitrate_kbps: 7,
                ..ClipConfig::default()
            };

            assert_eq!(
                config.effective_quality(),
                QualitySpec {
                    width,
                    height,
                    fps,
                    bitrate_kbps
                },
                "{preset:?}"
            );
        }
    }

    #[test]
    fn custom_keeps_the_stored_values() {
        let config = ClipConfig {
            quality: Some(QualityPreset::Custom),
            width: 854,
            height: 480,
            fps: 144,
            bitrate_kbps: 50_000,
            ..ClipConfig::default()
        };

        assert_eq!(
            config.effective_quality(),
            QualitySpec {
                width: 854,
                height: 480,
                fps: 144,
                bitrate_kbps: 50_000
            }
        );
    }

    #[test]
    fn every_offered_custom_value_survives_the_bounds() {
        for (width, height) in CUSTOM_RESOLUTIONS {
            for fps in CUSTOM_FPS {
                for bitrate_kbps in CUSTOM_BITRATES_KBPS {
                    let config = ClipConfig {
                        quality: Some(QualityPreset::Custom),
                        width,
                        height,
                        fps,
                        bitrate_kbps,
                        ..ClipConfig::default()
                    };

                    assert_eq!(
                        config.effective_quality(),
                        QualitySpec {
                            width,
                            height,
                            fps,
                            bitrate_kbps
                        },
                        "{width}x{height} {fps}fps {bitrate_kbps}kbps was altered"
                    );
                }
            }
        }
    }

    #[test]
    fn hand_edited_values_are_brought_into_range() {
        let config = ClipConfig {
            quality: Some(QualityPreset::Custom),
            width: 1921,
            height: 99_999,
            fps: 1,
            bitrate_kbps: 999_999,
            ..ClipConfig::default()
        };

        let quality = config.effective_quality();
        assert_eq!(quality.width, 1920);
        assert_eq!(quality.height, MAX_HEIGHT);
        assert_eq!(quality.fps, MIN_FPS);
        assert_eq!(quality.bitrate_kbps, MAX_BITRATE_KBPS);
        assert_eq!(quality.width % 2, 0);
        assert_eq!(quality.height % 2, 0);
    }

    #[test]
    fn a_config_without_the_new_fields_loads_unchanged() {
        let stored = serde_json::json!({
            "enabled": true,
            "buffer_seconds": 45,
            "width": 1920,
            "height": 1080,
            "fps": 60,
            "bitrate_kbps": 20_000,
            "encoder": "nvenc",
            "capture_audio": true,
        });

        let mut config: ClipConfig = serde_json::from_value(stored).expect("parses");
        assert_eq!(config.quality, None, "the field is absent, not defaulted");
        assert_eq!(config.codec, norisk_ipc::ClipCodec::H264);

        assert_eq!(
            config.effective_quality(),
            QualitySpec {
                width: 1920,
                height: 1080,
                fps: 60,
                bitrate_kbps: 20_000
            },
            "quality changed before normalize"
        );

        config.normalize();
        assert_eq!(config.quality, Some(QualityPreset::Custom));
        assert_eq!(
            config.effective_quality(),
            QualitySpec {
                width: 1920,
                height: 1080,
                fps: 60,
                bitrate_kbps: 20_000
            },
            "quality changed after normalize"
        );
    }

    #[test]
    fn an_unusual_old_config_becomes_custom_without_moving() {
        let mut config = ClipConfig {
            quality: None,
            width: 1600,
            height: 900,
            fps: 30,
            bitrate_kbps: 12_345,
            ..ClipConfig::default()
        };

        config.normalize();
        assert_eq!(config.quality, Some(QualityPreset::Custom));
        assert_eq!(
            config.effective_quality(),
            QualitySpec {
                width: 1600,
                height: 900,
                fps: 30,
                bitrate_kbps: 12_345
            }
        );
    }

    #[test]
    fn normalize_leaves_an_explicit_choice_alone() {
        let mut config = ClipConfig {
            quality: Some(QualityPreset::Custom),
            width: 1920,
            height: 1080,
            fps: 60,
            bitrate_kbps: 20_000,
            ..ClipConfig::default()
        };

        config.normalize();
        assert_eq!(config.quality, Some(QualityPreset::Custom));
    }

    #[test]
    fn a_fresh_config_is_internally_consistent() {
        let config = ClipConfig::default();
        let spec = QualityPreset::default().spec().expect("not Custom");

        assert_eq!(config.width, spec.width);
        assert_eq!(config.height, spec.height);
        assert_eq!(config.fps, spec.fps);
        assert_eq!(config.bitrate_kbps, spec.bitrate_kbps);
        assert_eq!(config.effective_quality(), spec);
    }

    #[test]
    fn the_capture_config_carries_the_effective_quality() {
        let config = ClipConfig {
            quality: Some(QualityPreset::Low),
            width: 1920,
            height: 1080,
            fps: 60,
            bitrate_kbps: 20_000,
            codec: norisk_ipc::ClipCodec::Av1,
            encoder: "nvenc".to_string(),
            ..ClipConfig::default()
        };

        let capture = config.to_capture_config();
        assert_eq!(capture.width, 640);
        assert_eq!(capture.height, 360);
        assert_eq!(capture.fps, 24);
        assert_eq!(capture.bitrate_kbps, 2_000);
        assert_eq!(capture.codec, norisk_ipc::ClipCodec::Av1);
        assert_eq!(capture.encoder, norisk_ipc::EncoderPreference::Nvenc);
    }

    #[test]
    fn a_low_quality_clip_fits_a_free_discord_upload() {
        let quality = QualityPreset::Low.spec().expect("not Custom");
        let audio_kbps = 160;
        let bytes = (quality.bitrate_kbps + audio_kbps) as u64 * 1000 / 8 * 30;

        assert!(bytes < 10 * 1000 * 1000, "a 30s Low clip is {bytes} bytes");
    }

    #[test]
    fn the_buffer_always_covers_the_clip_length() {
        for seconds in [MIN_CLIP_SECONDS, 15, 30, 60, MAX_CLIP_SECONDS] {
            let config = ClipConfig {
                pre_roll_seconds: seconds,
                ..ClipConfig::default()
            };

            assert!(
                config.effective_buffer_seconds() > seconds,
                "{seconds}s of clip needs more than {seconds}s of history"
            );
            assert_eq!(
                config.to_capture_config().buffer_seconds,
                config.effective_buffer_seconds()
            );
        }
    }

    #[test]
    fn an_absurd_clip_length_is_brought_into_range() {
        let huge = ClipConfig {
            pre_roll_seconds: 100_000,
            ..ClipConfig::default()
        };
        assert_eq!(
            huge.effective_buffer_seconds(),
            MAX_CLIP_SECONDS + BUFFER_HEADROOM_SECONDS
        );

        let tiny = ClipConfig {
            pre_roll_seconds: 0,
            ..ClipConfig::default()
        };
        assert!(tiny.effective_buffer_seconds() >= MIN_CLIP_SECONDS);
    }

    #[test]
    fn a_config_with_the_old_buffer_field_still_loads() {
        let stored = serde_json::json!({
            "enabled": true,
            "buffer_seconds": 45,
            "quality": "standard",
            "width": 1280,
            "height": 720,
            "fps": 60,
            "bitrate_kbps": 7_000,
            "encoder": "auto",
            "capture_audio": true,
            "pre_roll_seconds": 30,
        });

        let config: ClipConfig = serde_json::from_value(stored).expect("parses");
        assert_eq!(config.pre_roll_seconds, 30);
        assert_eq!(
            config.effective_buffer_seconds(),
            30 + BUFFER_HEADROOM_SECONDS
        );
    }

    #[test]
    fn matching_recognises_each_preset_and_nothing_else() {
        for preset in [
            QualityPreset::Low,
            QualityPreset::Standard,
            QualityPreset::High,
        ] {
            assert_eq!(QualityPreset::matching(preset.spec().unwrap()), preset);
        }

        assert_eq!(
            QualityPreset::matching(QualitySpec {
                width: 1280,
                height: 720,
                fps: 60,
                bitrate_kbps: 6_999,
            }),
            QualityPreset::Custom,
            "one number off is not Standard"
        );
    }

    #[test]
    fn a_changed_clip_setting_counts_as_a_change() {
        let current = LauncherConfig::default();

        let changes: Vec<(&str, Box<dyn Fn(&mut ClipConfig)>)> = vec![
            ("enabled", Box::new(|c: &mut ClipConfig| c.enabled = !c.enabled)),
            ("quality", Box::new(|c: &mut ClipConfig| c.quality = Some(QualityPreset::Low))),
            ("codec", Box::new(|c: &mut ClipConfig| c.codec = norisk_ipc::ClipCodec::Av1)),
            ("encoder", Box::new(|c: &mut ClipConfig| c.encoder = "nvenc".into())),
            ("bitrate", Box::new(|c: &mut ClipConfig| c.bitrate_kbps = 55_000)),
            ("resolution", Box::new(|c: &mut ClipConfig| c.width = 854)),
            ("fps", Box::new(|c: &mut ClipConfig| c.fps = 144)),
            ("clip length", Box::new(|c: &mut ClipConfig| c.pre_roll_seconds = 45)),
            ("audio", Box::new(|c: &mut ClipConfig| c.capture_audio = !c.capture_audio)),
            (
                "audio source",
                Box::new(|c: &mut ClipConfig| c.audio_source = norisk_ipc::AudioSourceChoice::GameOnly),
            ),
            (
                "audio device",
                Box::new(|c: &mut ClipConfig| c.audio_device_id = Some("{some-endpoint}".into())),
            ),
            ("save hotkey", Box::new(|c: &mut ClipConfig| c.hotkey_save = "F9".into())),
            ("toggle hotkey", Box::new(|c: &mut ClipConfig| c.hotkey_toggle = "Ctrl+F9".into())),
            (
                "output folder",
                Box::new(|c: &mut ClipConfig| c.output_dir = Some(PathBuf::from("D:/clips"))),
            ),
        ];

        for (what, change) in changes {
            let mut next = current.clone();
            change(&mut next.clips);
            assert!(
                differs_ignoring_version(&current, &next),
                "changing the {what} setting must be saved"
            );
        }
    }

    #[test]
    fn an_unchanged_config_is_not_rewritten() {
        let current = LauncherConfig::default();
        assert!(!differs_ignoring_version(&current, &current.clone()));
    }

    #[test]
    fn the_version_alone_is_not_a_change() {
        let current = LauncherConfig::default();
        let mut next = current.clone();
        next.version = current.version.wrapping_add(1);

        assert!(!differs_ignoring_version(&current, &next));
    }

    #[test]
    fn an_unnormalised_config_is_not_a_change() {
        let mut current = LauncherConfig::default();
        current.clips.quality = Some(QualityPreset::Standard);

        let mut next = current.clone();
        next.clips.quality = None;

        assert!(
            !differs_ignoring_version(&current, &next),
            "normalising must not look like an edit, or every save would write again"
        );
    }

    #[test]
    fn other_settings_still_count_as_changes() {
        let current = LauncherConfig::default();

        let mut experimental = current.clone();
        experimental.is_experimental = !current.is_experimental;
        assert!(differs_ignoring_version(&current, &experimental));

        let mut memory = current.clone();
        memory.global_memory_settings.max += 1024;
        assert!(differs_ignoring_version(&current, &memory));
    }

    #[test]
    fn the_wire_names_are_stable() {
        for (preset, name) in [
            (QualityPreset::Low, "low"),
            (QualityPreset::Standard, "standard"),
            (QualityPreset::High, "high"),
            (QualityPreset::Custom, "custom"),
        ] {
            assert_eq!(
                serde_json::to_value(preset).unwrap(),
                serde_json::json!(name)
            );
        }
    }
}

#[test]
fn the_backend_follows_the_dev_server_only_in_experimental_mode() {
    let backend = |is_experimental, dev_server: Option<&str>| {
        LauncherConfig { is_experimental, dev_server: dev_server.map(str::to_string), ..Default::default() }.backend_domain()
    };
    let dev = Some("https://Feature.developer.noriskclient.dev/");
    assert_eq!(backend(true, dev), "feature.developer.noriskclient.dev");
    assert_eq!(backend(true, None), "noriskclient.dev");
    assert_eq!(backend(true, Some("not a host")), "noriskclient.dev");
    assert_eq!(backend(false, dev), "norisk.gg");
}
