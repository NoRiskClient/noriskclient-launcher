use norisk_voice::call::CallMachine;
use norisk_voice::control::{CallMember, CallSnapshot, Ringing, ServerControl};
use norisk_voice::view::{VoicePhase, VoiceView};
use uuid::Uuid;

const ME: Uuid = Uuid::from_u128(1);
const FRIEND: Uuid = Uuid::from_u128(2);
const GROUP: Uuid = Uuid::from_u128(7);

fn snapshot(members: &[Uuid], ringing: &[Uuid]) -> ServerControl {
    ServerControl::CallState(CallSnapshot {
        group: GROUP,
        caller: FRIEND,
        started_at: 1_000,
        members: members.iter().map(|p| CallMember { player: *p, muted: false, deafened: *p == FRIEND }).collect(),
        ringing: ringing.iter().map(|p| Ringing { player: *p, ms_left: 9_000 }).collect(),
        sharers: vec![],
    })
}

fn machine() -> CallMachine {
    let mut m = CallMachine::default();
    m.set_me(ME);
    m
}

#[test]
fn an_idle_launcher_shows_nothing() {
    let view = VoiceView::of(&machine());
    assert_eq!(view.phase, VoicePhase::Idle);
    assert!(view.calls.is_empty() && view.rings.is_empty());
}

#[test]
fn an_incoming_call_shows_the_ring_and_the_call_behind_it() {
    let mut m = machine();
    m.server(ServerControl::CallRing { group: GROUP, from: FRIEND, from_name: "Alex".into(), ring_ms: 30_000 });
    m.server(snapshot(&[FRIEND], &[ME]));
    let view = VoiceView::of(&m);
    assert_eq!(view.phase, VoicePhase::Idle);
    assert_eq!((view.rings[0].from, view.rings[0].from_name.as_deref()), (FRIEND, Some("Alex")));
    assert_eq!(view.calls[0].ringing[0].uuid, ME);
    assert!(!view.calls[0].joined);
}

#[test]
fn the_joined_call_is_marked_and_members_carry_their_status() {
    let mut m = machine();
    m.server(snapshot(&[FRIEND], &[]));
    m.join(GROUP);
    assert_eq!(VoiceView::of(&m).phase, VoicePhase::Joining);
    m.server(snapshot(&[FRIEND, ME], &[]));
    let view = VoiceView::of(&m);
    assert_eq!((view.phase, view.group), (VoicePhase::InCall, Some(GROUP)));
    assert!(view.calls[0].joined);
    assert!(view.calls[0].members[0].deafened);
}

#[test]
fn a_moved_call_names_the_other_device() {
    let mut m = machine();
    m.server(snapshot(&[FRIEND], &[]));
    m.join(GROUP);
    m.server(ServerControl::VoiceMoved("game".into()));
    let view = VoiceView::of(&m);
    assert_eq!((view.phase, view.moved_to.as_deref()), (VoicePhase::Moved, Some("game")));
}

#[test]
fn the_view_is_camel_case_json() {
    let mut m = machine();
    m.server(snapshot(&[FRIEND], &[ME]));
    let json = serde_json::to_value(VoiceView::of(&m)).unwrap();
    assert_eq!(json["phase"], "idle");
    assert_eq!(json["calls"][0]["startedAt"], 1_000);
    assert_eq!(json["calls"][0]["ringing"][0]["msLeft"], 9_000);
    assert_eq!(json["rings"][0]["fromName"], serde_json::Value::Null);
}

#[test]
fn deafening_shows_as_muted_too() {
    let mut m = machine();
    m.set_deafened(true);
    let view = VoiceView::of(&m);
    assert!(view.muted && view.deafened);
}
