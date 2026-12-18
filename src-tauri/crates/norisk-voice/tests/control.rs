mod support;

use norisk_voice::control::{self, CallEndReason, CallMember, CallSnapshot, Ringing, Sharer, ShareToken, ClientControl, GatewayTransport, GroupKind, PlayerState, ServerControl, VoiceControl};
use std::sync::Mutex;
use support::*;
use uuid::Uuid;

fn frame(channel: &str, payload: impl FnOnce(&mut Vec<u8>)) -> Vec<u8> {
    let mut out = Vec::new();
    mc_string(&mut out, channel);
    payload(&mut out);
    out
}

#[test]
fn join_and_request_secret_bodies() {
    assert_eq!(ClientControl::Join { name: "Steve_99" }.encode(), frame("nrc:join", |o| mc_string(o, "Steve_99")));
    assert_eq!(ClientControl::RequestSecret.encode(), frame("voicechat:request_secret", |o| o.extend(20i32.to_be_bytes())));
    assert_eq!(ClientControl::Leave.encode(), frame("nrc:leave", |_| {}));
}

#[test]
fn group_bodies() {
    let id = Uuid::from_u128(3);
    assert_eq!(
        ClientControl::CreateGroup { name: "Call", password: Some("pw"), kind: GroupKind::Isolated }.encode(),
        frame("voicechat:create_group", |o| {
            mc_string(o, "Call");
            o.push(1);
            mc_string(o, "pw");
            o.extend(2i16.to_be_bytes());
        })
    );
    assert_eq!(
        ClientControl::SetGroup { group: id, password: None }.encode(),
        frame("voicechat:set_group", |o| {
            o.extend(id.as_u128().to_be_bytes());
            o.push(0);
        })
    );
    assert_eq!(ClientControl::LeaveGroup.encode(), frame("voicechat:leave_group", |_| {}));
}

fn secret_frame() -> Vec<u8> {
    frame("voicechat:secret", |o| {
        o.extend([7u8; 16]);
        o.extend(5555i32.to_be_bytes());
        o.extend(Uuid::from_u128(1).as_u128().to_be_bytes());
        o.push(0);
        o.extend(1024i32.to_be_bytes());
        o.extend(48.0f64.to_be_bytes());
        o.extend(1000i32.to_be_bytes());
        o.push(1);
        mc_string(o, "voice.norisk.gg:5555");
        o.push(1);
    })
}

#[test]
fn decodes_secret() {
    let Some(ServerControl::Secret(s)) = ServerControl::decode(&secret_frame()).unwrap() else { panic!() };
    assert_eq!(s.secret.as_bytes(), &[7u8; 16]);
    assert_eq!((s.port, s.player, s.codec, s.mtu, s.keep_alive_ms, s.groups), (5555, Uuid::from_u128(1), 0, 1024, 1000, true));
    assert_eq!(s.distance, 48.0);
    assert_eq!(s.voice_host, "voice.norisk.gg:5555");
    assert_eq!(s.server_address(), "voice.norisk.gg:5555");
    assert!(!format!("{s:?}").contains("7, 7"));
}

#[test]
fn voice_host_without_port_uses_secret_port() {
    let mut body = secret_frame();
    let host = b"voice.norisk.gg:5555";
    let at = body.len() - 1 - host.len() - 1;
    body.truncate(at);
    mc_string(&mut body, "voice.norisk.gg");
    body.push(1);
    let Some(ServerControl::Secret(s)) = ServerControl::decode(&body).unwrap() else { panic!() };
    assert_eq!(s.server_address(), "voice.norisk.gg:5555");
}

#[test]
fn decodes_group_frames_and_denied() {
    let id = Uuid::from_u128(4);
    let joined = frame("voicechat:joined_group", |o| {
        o.push(1);
        o.extend(id.as_u128().to_be_bytes());
        o.push(0);
    });
    assert_eq!(ServerControl::decode(&joined).unwrap(), Some(ServerControl::JoinedGroup { group: Some(id), wrong_password: false }));
    let add = frame("voicechat:add_group", |o| {
        o.extend(id.as_u128().to_be_bytes());
        mc_string(o, "Alex's Group");
        o.extend([1, 0, 1]);
        o.extend(2i16.to_be_bytes());
    });
    let Some(ServerControl::AddGroup(g)) = ServerControl::decode(&add).unwrap() else { panic!() };
    assert_eq!((g.id, g.name.as_str(), g.has_password, g.hidden, g.kind), (id, "Alex's Group", true, true, GroupKind::Isolated));
    let removed = frame("voicechat:remove_group", |o| o.extend(id.as_u128().to_be_bytes()));
    assert_eq!(ServerControl::decode(&removed).unwrap(), Some(ServerControl::RemoveGroup(id)));
    let denied = frame("nrc:denied", |o| mc_string(o, "banned"));
    assert_eq!(ServerControl::decode(&denied).unwrap(), Some(ServerControl::Denied("banned".into())));
    assert_eq!(ServerControl::decode(&frame("voicechat:add_category", |_| {})).unwrap(), None);
}

#[test]
fn gateway_framing() {
    let body = ClientControl::LeaveGroup.encode();
    let binary = control::gateway_binary_frame(&body);
    assert_eq!(&binary[..2], &(13u16).to_be_bytes());
    assert_eq!(&binary[2..15], b"nrc_voice:svc");
    assert_eq!(&binary[15..], &body[..]);

    use base64::Engine;
    let text = format!("nrc_voice:svc {}", base64::engine::general_purpose::STANDARD.encode(&body));
    assert_eq!(control::parse_gateway_text(&text), Some(body));
    assert_eq!(control::parse_gateway_text("nrc_chat:typing {}"), None);
}

#[derive(Default)]
struct Recorder(Mutex<Vec<Vec<u8>>>);

impl GatewayTransport for Recorder {
    fn send_binary(&self, frame: Vec<u8>) -> bool {
        self.0.lock().unwrap().push(frame);
        true
    }
}

#[test]
fn voice_control_sends_through_transport() {
    let transport = Recorder::default();
    let voice = VoiceControl::new(&transport);
    let friend = Uuid::from_u128(9);
    assert!(voice.send(&ClientControl::Join { name: "Steve" }));
    assert!(voice.send(&ClientControl::RequestSecret));
    assert!(voice.send(&ClientControl::Call(&[friend])));
    let sent = transport.0.lock().unwrap();
    assert_eq!(sent.len(), 3);
    assert_eq!(sent[0], control::gateway_binary_frame(&ClientControl::Join { name: "Steve" }.encode()));
    assert_eq!(sent[2], control::gateway_binary_frame(&ClientControl::Call(&[friend]).encode()));
}

#[test]
fn invalid_frames_are_not_sent() {
    let transport = Recorder::default();
    let voice = VoiceControl::new(&transport);
    assert!(!voice.send(&ClientControl::Join { name: "no spaces" }));
    assert!(!voice.send(&ClientControl::Call(&[])));
    assert!(!voice.send(&ClientControl::Call(&[Uuid::from_u128(1); 10])));
    assert!(!voice.send(&ClientControl::CallInvite { group: Uuid::from_u128(7), players: &[] }));
    assert!(!voice.send(&ClientControl::CallChat("not-a-chat-id")));
    assert!(transport.0.lock().unwrap().is_empty());
}

fn uuid_bytes(o: &mut Vec<u8>, id: Uuid) {
    o.extend(id.as_u128().to_be_bytes());
}

#[test]
fn call_bodies_match_the_server() {
    let (a, b, group) = (Uuid::from_u128(1), Uuid::from_u128(2), Uuid::from_u128(7));
    assert_eq!(
        ClientControl::Call(&[a, b]).encode(),
        frame("nrc:call", |o| {
            varint(o, 2);
            uuid_bytes(o, a);
            uuid_bytes(o, b);
        })
    );
    assert_eq!(ClientControl::CallAccept(group).encode(), frame("nrc:call_accept", |o| uuid_bytes(o, group)));
    assert_eq!(ClientControl::CallDecline(group).encode(), frame("nrc:call_decline", |o| uuid_bytes(o, group)));
}

#[test]
fn decodes_call_frames() {
    let (group, caller, x, y) = (Uuid::from_u128(7), Uuid::from_u128(1), Uuid::from_u128(2), Uuid::from_u128(3));
    let started = frame("nrc:call_started", |o| {
        uuid_bytes(o, group);
        varint(o, 2);
        uuid_bytes(o, x);
        uuid_bytes(o, y);
    });
    assert_eq!(ServerControl::decode(&started).unwrap(), Some(ServerControl::CallStarted { group, invited: vec![x, y] }));
    let ring = frame("nrc:call_ring", |o| {
        uuid_bytes(o, group);
        uuid_bytes(o, caller);
        mc_string(o, "Steve");
        o.extend(30_000i32.to_be_bytes());
    });
    assert_eq!(
        ServerControl::decode(&ring).unwrap(),
        Some(ServerControl::CallRing { group, from: caller, from_name: "Steve".into(), ring_ms: 30_000 })
    );
    let end = frame("nrc:call_end", |o| {
        uuid_bytes(o, Uuid::nil());
        mc_string(o, "not_allowed");
    });
    assert_eq!(ServerControl::decode(&end).unwrap(), Some(ServerControl::CallEnd { group: Uuid::nil(), reason: CallEndReason::NotAllowed }));
    let moved = frame("nrc:voice_moved", |o| mc_string(o, "game"));
    assert_eq!(ServerControl::decode(&moved).unwrap(), Some(ServerControl::VoiceMoved("game".into())));
}

#[test]
fn every_end_reason_round_trips_and_unknown_ones_stay_readable() {
    for reason in ["answered", "declined", "timeout", "cancelled", "ended", "unavailable", "not_allowed", "rate_limited", "full", "no_response"] {
        assert_eq!(CallEndReason::parse(reason).as_str(), reason);
    }
    assert_eq!(CallEndReason::parse("something_new"), CallEndReason::Other);
}

#[test]
fn decodes_player_states() {
    let (player, group) = (Uuid::from_u128(5), Uuid::from_u128(7));
    let state = |o: &mut Vec<u8>, grouped: bool| {
        o.extend([0, 0]);
        uuid_bytes(o, player);
        mc_string(o, "Alex");
        o.push(u8::from(grouped));
        if grouped {
            uuid_bytes(o, group);
        }
    };
    let expected = |grouped: bool| PlayerState { player, name: "Alex".into(), disabled: false, disconnected: false, group: grouped.then_some(group) };
    assert_eq!(ServerControl::decode(&frame("voicechat:state", |o| state(o, true))).unwrap(), Some(ServerControl::States(vec![expected(true)])));
    let many = frame("voicechat:states", |o| {
        o.extend(2i32.to_be_bytes());
        state(o, true);
        state(o, false);
    });
    assert_eq!(ServerControl::decode(&many).unwrap(), Some(ServerControl::States(vec![expected(true), expected(false)])));
    let removed = frame("voicechat:remove_state", |o| uuid_bytes(o, player));
    assert_eq!(ServerControl::decode(&removed).unwrap(), Some(ServerControl::RemoveState(player)));
}

#[test]
fn private_call_bodies_match_the_server() {
    let (group, a, b) = (Uuid::from_u128(7), Uuid::from_u128(1), Uuid::from_u128(2));
    let chat = "65f0c0ffee0000000000abcd";
    assert_eq!(ClientControl::CallChat(chat).encode(), frame("nrc:call_chat", |o| mc_string(o, chat)));
    assert_eq!(ClientControl::CallJoin(group).encode(), frame("nrc:call_join", |o| uuid_bytes(o, group)));
    assert_eq!(
        ClientControl::CallInvite { group, players: &[a, b] }.encode(),
        frame("nrc:call_invite", |o| {
            uuid_bytes(o, group);
            varint(o, 2);
            uuid_bytes(o, a);
            uuid_bytes(o, b);
        })
    );
    assert_eq!(ClientControl::VoiceStatus { muted: true, deafened: false }.encode(), frame("nrc:voice_status", |o| o.extend([1, 0])));
}

#[test]
fn calls_reach_up_to_nine_friends_and_chat_ids_are_checked() {
    let transport = Recorder::default();
    let voice = VoiceControl::new(&transport);
    assert!(voice.send(&ClientControl::Call(&[Uuid::from_u128(1); 9])));
    assert!(voice.send(&ClientControl::CallChat("65f0c0ffee0000000000abcd")));
    assert!(voice.send(&ClientControl::CallInvite { group: Uuid::from_u128(7), players: &[Uuid::from_u128(2)] }));
    assert!(voice.send(&ClientControl::CallJoin(Uuid::from_u128(7))));
    assert!(voice.send(&ClientControl::VoiceStatus { muted: false, deafened: true }));
    assert_eq!(transport.0.lock().unwrap().len(), 5);
}

#[test]
fn decodes_the_call_state_snapshot() {
    let (group, caller, ringing) = (Uuid::from_u128(7), Uuid::from_u128(1), Uuid::from_u128(3));
    let body = frame("nrc:call_state", |o| {
        uuid_bytes(o, group);
        uuid_bytes(o, caller);
        o.extend(1_700_000_000_000i64.to_be_bytes());
        varint(o, 1);
        uuid_bytes(o, caller);
        o.extend([1, 0]);
        varint(o, 1);
        uuid_bytes(o, ringing);
        o.extend(12_000i32.to_be_bytes());
    });
    assert_eq!(
        ServerControl::decode(&body).unwrap(),
        Some(ServerControl::CallState(CallSnapshot {
            group,
            caller,
            started_at: 1_700_000_000_000,
            members: vec![CallMember { player: caller, muted: true, deafened: false }],
            ringing: vec![Ringing { player: ringing, ms_left: 12_000 }],
            sharers: vec![],
        }))
    );
}

#[test]
fn a_snapshot_with_too_many_members_is_rejected() {
    let body = frame("nrc:call_state", |o| {
        uuid_bytes(o, Uuid::from_u128(7));
        uuid_bytes(o, Uuid::from_u128(1));
        o.extend(0i64.to_be_bytes());
        varint(o, 11);
    });
    assert!(ServerControl::decode(&body).is_err());
}

#[test]
fn decodes_sharers_and_watchers_after_the_ringing_list() {
    let (group, sharer, watcher) = (Uuid::from_u128(7), Uuid::from_u128(1), Uuid::from_u128(3));
    let body = frame("nrc:call_state", |o| {
        uuid_bytes(o, group);
        uuid_bytes(o, sharer);
        o.extend(0i64.to_be_bytes());
        varint(o, 0);
        varint(o, 0);
        varint(o, 1);
        uuid_bytes(o, sharer);
        varint(o, 1);
        uuid_bytes(o, watcher);
    });
    let Ok(Some(ServerControl::CallState(snapshot))) = ServerControl::decode(&body) else { panic!("no snapshot") };
    assert_eq!(snapshot.sharers, vec![Sharer { player: sharer, watchers: vec![watcher] }]);
}

#[test]
fn share_frames_match_the_server() {
    let (group, sharer) = (Uuid::from_u128(7), Uuid::from_u128(2));
    assert_eq!(ClientControl::ShareStart(group).encode(), frame("nrc:share_start", |o| uuid_bytes(o, group)));
    assert_eq!(ClientControl::ShareStop(group).encode(), frame("nrc:share_stop", |o| uuid_bytes(o, group)));
    assert_eq!(
        ClientControl::ShareWatch { group, sharer }.encode(),
        frame("nrc:share_watch", |o| {
            uuid_bytes(o, group);
            uuid_bytes(o, sharer);
        })
    );
    let body = frame("nrc:share_token", |o| {
        uuid_bytes(o, group);
        uuid_bytes(o, sharer);
        mc_string(o, "watch");
        mc_string(o, "jwt");
        mc_string(o, "https://share");
    });
    assert_eq!(
        ServerControl::decode(&body).unwrap(),
        Some(ServerControl::ShareToken(ShareToken { group, sharer, role: "watch".into(), token: "jwt".into(), url: "https://share".into() }))
    );
    let busy = frame("nrc:share_error", |o| {
        uuid_bytes(o, group);
        mc_string(o, "busy");
    });
    assert_eq!(ServerControl::decode(&busy).unwrap(), Some(ServerControl::ShareError { group, reason: "busy".into() }));
    let denied = frame("nrc:ctl_denied", |o| {
        uuid_bytes(o, group);
        uuid_bytes(o, sharer);
    });
    assert_eq!(ServerControl::decode(&denied).unwrap(), Some(ServerControl::ControlDenied { group, sharer }));
}
