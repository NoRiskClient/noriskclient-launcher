use noriskclient_launcher_v3_lib::state::config_state::{VoiceConfig, VoiceTuning};
use serde_json::json;

#[test]
fn an_old_voice_config_gets_default_tuning() {
    let config: VoiceConfig = serde_json::from_value(json!({ "input_device": "Mic" })).unwrap();
    assert_eq!(config.input_device.as_deref(), Some("Mic"));
    assert_eq!(config.tuning, VoiceTuning::default());
    assert!(config.tuning.noise_suppression);
    assert_eq!(config.tuning.input_volume, 100);
}

#[test]
fn tuning_is_stored_next_to_the_devices() {
    let config: VoiceConfig = serde_json::from_value(json!({ "input_volume": 150, "noise_suppression": false, "threshold_db": -30 })).unwrap();
    assert_eq!(config.tuning, VoiceTuning { input_volume: 150, output_volume: 100, noise_suppression: false, threshold_db: -30, sound_volume: 100 });
    let saved = serde_json::to_value(&config).unwrap();
    assert_eq!(saved["input_volume"], 150);
    assert_eq!(saved["threshold_db"], -30);
}

#[test]
fn tuning_out_of_range_is_clamped_to_what_the_settings_offer() {
    let wild = VoiceTuning { input_volume: 60_000, output_volume: 999, noise_suppression: true, threshold_db: -500, sound_volume: 300 };
    assert_eq!(wild.clamped(), VoiceTuning { input_volume: 200, output_volume: 200, noise_suppression: true, threshold_db: -60, sound_volume: 100 });
    assert_eq!(VoiceTuning { threshold_db: 12, ..VoiceTuning::default() }.clamped().threshold_db, 0);
    assert_eq!(VoiceTuning::default().clamped(), VoiceTuning::default());
}
