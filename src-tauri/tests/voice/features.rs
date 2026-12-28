use norisk_voice::call::CallMachine;
use norisk_voice::view::{CallView, RingView, ShareView, VoicePhase, VoiceView};
use noriskclient_launcher_v3_lib::feature_flags::{FeatureFlags, FlagState};
use noriskclient_launcher_v3_lib::voice::features::CallFeatures;
use std::collections::BTreeMap;
use uuid::Uuid;

fn flags(states: &[(&str, bool)]) -> FeatureFlags {
    FeatureFlags { flags: states.iter().map(|(key, enabled)| ((*key).to_owned(), FlagState { enabled: *enabled, value: None })).collect() }
}

fn view_in_call() -> VoiceView {
    let (group, friend) = (Uuid::from_u128(1), Uuid::from_u128(2));
    let call = CallView {
        group,
        caller: friend,
        started_at: 1,
        joined: true,
        members: Vec::new(),
        ringing: Vec::new(),
        sharers: BTreeMap::new(),
        shares: vec![ShareView { sharer: friend, viewers: Vec::new() }],
    };
    let ring = RingView { group: Uuid::from_u128(3), from: friend, from_name: None, ring_ms: 1000 };
    VoiceView { phase: VoicePhase::InCall, group: Some(group), calls: vec![call], rings: vec![ring], ..VoiceView::of(&CallMachine::default()) }
}

#[test]
fn unknown_flags_use_the_default() {
    for default in [true, false] {
        let features = CallFeatures::from_flags(&flags(&[]), default);
        assert_eq!((features.voice, features.screen_share), (default, default));
    }
}

#[test]
fn screen_sharing_needs_calls() {
    let features = CallFeatures::from_flags(&flags(&[("calls.voice", false), ("calls.screen-share", true)]), true);
    assert_eq!(features, CallFeatures { voice: false, screen_share: false });
}

#[test]
fn a_view_without_calls_shows_no_call_and_no_ring() {
    let state = CallFeatures { voice: false, screen_share: false }.state_of(view_in_call());
    assert!(!state.enabled);
    assert_eq!((state.view.phase, state.view.group), (VoicePhase::Idle, None));
    assert!(state.view.calls.is_empty() && state.view.rings.is_empty());
}

#[test]
fn a_view_without_screen_sharing_keeps_the_call() {
    let state = CallFeatures { voice: true, screen_share: false }.state_of(view_in_call());
    assert!(state.enabled);
    assert!(state.view.calls[0].joined && state.view.calls[0].shares.is_empty());
    assert_eq!(state.view.rings.len(), 1);
}

#[test]
fn the_state_reaches_the_window_as_one_flat_object() {
    let json = serde_json::to_value(CallFeatures { voice: true, screen_share: true }.state_of(view_in_call())).unwrap();
    assert_eq!(json["enabled"], true);
    assert_eq!(json["phase"], "inCall");
    assert_eq!(json["calls"][0]["shares"].as_array().unwrap().len(), 1);
}
