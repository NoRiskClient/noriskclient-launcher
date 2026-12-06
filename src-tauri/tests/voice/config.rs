use noriskclient_launcher_v3_lib::state::config_state::{PeerVoice, VoiceConfig, VoiceTuning};
use uuid::Uuid;
use serde_json::json;

fn peer(config: &VoiceConfig, player: Uuid) -> PeerVoice {
    config.peers.get(&player).copied().unwrap_or_default()
}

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

#[test]
fn peer_settings_default_to_full_volume_unmuted() {
    let config: VoiceConfig = serde_json::from_value(json!({ "input_device": "Mic" })).unwrap();
    assert_eq!(peer(&config, Uuid::from_u128(7)), PeerVoice::default());
    assert_eq!(PeerVoice::default(), PeerVoice { volume: 100, muted: false });
}

#[test]
fn peer_settings_are_clamped_persisted_and_defaults_dropped() {
    let (loud, quiet) = (Uuid::from_u128(1), Uuid::from_u128(2));
    let mut config = VoiceConfig::default();
    config.set_peer(loud, PeerVoice { volume: 999, muted: false });
    config.set_peer(quiet, PeerVoice { volume: 100, muted: true });
    assert_eq!(peer(&config, loud).volume, 200);
    let restored: VoiceConfig = serde_json::from_value(serde_json::to_value(&config).unwrap()).unwrap();
    assert_eq!(restored, config);
    assert!(peer(&restored, quiet).muted);
    config.set_peer(loud, PeerVoice::default());
    config.set_peer(quiet, PeerVoice::default());
    assert_eq!(serde_json::to_value(&config).unwrap(), serde_json::to_value(VoiceConfig::default()).unwrap());
}

#[test]
fn peer_gain_is_volume_as_a_factor_and_zero_when_muted() {
    assert_eq!(PeerVoice { volume: 50, muted: false }.gain(), 0.5);
    assert_eq!(PeerVoice { volume: 150, muted: true }.gain(), 0.0);
}
