mod support;

use norisk_voice::control::{self, ClientControl, GatewayTransport, GroupKind, ServerControl, VoiceControl};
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
    assert_eq!(ServerControl::decode(&frame("voicechat:states", |_| {})).unwrap(), None);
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
    assert!(voice.join("Steve"));
    assert!(voice.request_secret());
    assert!(voice.start_private_call("secret-pw"));
    let sent = transport.0.lock().unwrap();
    assert_eq!(sent.len(), 3);
    assert_eq!(sent[0], control::gateway_binary_frame(&ClientControl::Join { name: "Steve" }.encode()));
    assert_eq!(
        sent[2],
        control::gateway_binary_frame(&ClientControl::CreateGroup { name: "Call", password: Some("secret-pw"), kind: GroupKind::Isolated }.encode())
    );
}

#[test]
fn invalid_names_are_not_sent() {
    let transport = Recorder::default();
    let voice = VoiceControl::new(&transport);
    assert!(!voice.join("no spaces"));
    assert!(!voice.start_private_call(" leading"));
    assert!(transport.0.lock().unwrap().is_empty());
}
