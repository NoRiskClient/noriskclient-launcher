mod support;

use norisk_voice::control::{ClientControl, ServerControl};
use norisk_voice::game_control::{ControlInput, GameControl, GameControlEvent};
use support::*;
use uuid::Uuid;

const GROUP: Uuid = Uuid::from_u128(7);
const SHARER: Uuid = Uuid::from_u128(2);
const PLAYER: Uuid = Uuid::from_u128(3);
const INPUT: ControlInput = ControlInput { keys: 0x8000_0001, yaw: -2, pitch: 3, stamp: 9 };
const INPUT_BYTES: [u8; 12] = [0x80, 0, 0, 1, 0xff, 0xfe, 0, 3, 0, 0, 0, 9];

fn frame(channel: &str, ids: &[Uuid], rest: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    mc_string(&mut out, channel);
    for id in ids {
        out.extend_from_slice(id.as_bytes());
    }
    out.extend_from_slice(rest);
    out
}

fn received(channel: &str, ids: &[Uuid], rest: &[u8]) -> Option<GameControlEvent> {
    match ServerControl::decode(&frame(channel, ids, rest)).unwrap() {
        Some(ServerControl::Game(event)) => Some(event),
        _ => None,
    }
}

#[test]
fn sent_control_frames_match_the_server() {
    let cases = [
        (GameControl::Ask { group: GROUP, sharer: SHARER }, frame("nrc:ctl_ask", &[GROUP, SHARER], &[])),
        (GameControl::Grant { group: GROUP, player: PLAYER, perms: 0x0113 }, frame("nrc:ctl_grant", &[GROUP, PLAYER], &[1, 0x13])),
        (GameControl::Accept { group: GROUP, sharer: SHARER }, frame("nrc:ctl_accept", &[GROUP, SHARER], &[])),
        (GameControl::Deny { group: GROUP, player: PLAYER }, frame("nrc:ctl_deny", &[GROUP, PLAYER], &[])),
        (GameControl::Perms { group: GROUP, perms: 31 }, frame("nrc:ctl_perms", &[GROUP], &[0, 31])),
        (GameControl::End { group: GROUP, sharer: SHARER }, frame("nrc:ctl_end", &[GROUP, SHARER], &[])),
        (GameControl::Input { group: GROUP, sharer: SHARER, input: INPUT }, frame("nrc:ctl_input", &[GROUP, SHARER], &INPUT_BYTES)),
    ];
    for (message, expected) in cases {
        assert_eq!(ClientControl::Game(message).encode_valid(), Some(expected), "{message:?}");
    }
}

#[test]
fn received_control_frames_are_read() {
    assert_eq!(received("nrc:ctl_ask", &[GROUP, PLAYER], &[]), Some(GameControlEvent::Ask { group: GROUP, from: PLAYER }));
    assert_eq!(received("nrc:ctl_denied", &[GROUP, SHARER], &[]), Some(GameControlEvent::Denied { group: GROUP, sharer: SHARER }));
    assert_eq!(received("nrc:ctl_input", &[GROUP, PLAYER], &INPUT_BYTES), Some(GameControlEvent::Input { group: GROUP, from: PLAYER, input: INPUT }));
    let controlled = [&[1][..], PLAYER.as_bytes(), &[0, 31, 1]].concat();
    assert_eq!(
        received("nrc:ctl_state", &[GROUP, SHARER], &controlled),
        Some(GameControlEvent::State { group: GROUP, sharer: SHARER, controller: Some(PLAYER), perms: 31, active: true })
    );
    assert_eq!(
        received("nrc:ctl_state", &[GROUP, SHARER], &[0, 0, 0, 0]),
        Some(GameControlEvent::State { group: GROUP, sharer: SHARER, controller: None, perms: 0, active: false })
    );
    assert_eq!(received("nrc:ctl_unknown", &[GROUP], &[]), None);
    assert!(ServerControl::decode(&frame("nrc:ctl_input", &[GROUP], &[])).is_err());
}
