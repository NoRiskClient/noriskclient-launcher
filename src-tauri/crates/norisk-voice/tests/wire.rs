mod support;

use norisk_voice::wire::crypto::{Cipher, Secret};
use norisk_voice::wire::udp::{self, ClientPacket, ServerPacket};
use norisk_voice::wire::WireError;
use support::*;
use uuid::Uuid;

fn cipher() -> Cipher {
    Cipher::new(&Secret::new(KEY))
}

#[test]
fn gcm_matches_nist_vector_layout() {
    let key = [0xfe, 0xff, 0xe9, 0x92, 0x86, 0x65, 0x73, 0x1c, 0x6d, 0x6a, 0x8f, 0x94, 0x67, 0x30, 0x83, 0x08];
    let iv = [0xca, 0xfe, 0xba, 0xbe, 0xfa, 0xce, 0xdb, 0xad, 0xde, 0xca, 0xf8, 0x88];
    let plain = [0xd9, 0x31, 0x32, 0x25, 0xf8, 0x84, 0x06, 0xe5, 0xa5, 0x59, 0x09, 0xc5, 0xaf, 0xf5, 0x26, 0x9a];
    let sealed = server_seal(&key, iv, &plain);
    assert_eq!(&sealed[12..28], &[0x42, 0x83, 0x1e, 0xc2, 0x21, 0x77, 0x74, 0x24, 0x4b, 0x72, 0x21, 0xb7, 0x84, 0xd0, 0xd4, 0x9c]);
    let mut ours = sealed.clone();
    assert_eq!(Cipher::new(&Secret::new(key)).open(&mut ours).unwrap(), plain);
}

#[test]
fn seal_round_trips_and_has_iv_and_tag() {
    for len in [0usize, 1, 16, 1275] {
        let plain: Vec<u8> = (0..len).map(|i| i as u8).collect();
        let mut sealed = Vec::new();
        cipher().seal(&plain, &mut sealed);
        assert_eq!(sealed.len(), 12 + len + 16);
        assert_eq!(server_open(&KEY, &sealed).unwrap(), plain);
        assert_eq!(cipher().open(&mut sealed).unwrap(), plain);
    }
}

#[test]
fn wrong_key_and_tampering_are_rejected() {
    let mut sealed = Vec::new();
    cipher().seal(b"hello", &mut sealed);
    let other = Cipher::new(&Secret::new(*b"fedcba9876543210"));
    assert!(other.open(&mut sealed.clone()).is_none());
    sealed[13] ^= 1;
    assert!(cipher().open(&mut sealed).is_none());
    assert!(cipher().open(&mut [0u8; 27]).is_none());
}

#[test]
fn mic_decodes_with_server_layout() {
    let player = Uuid::from_u128(7);
    let datagram = udp::encode_client(&cipher(), player, &ClientPacket::Mic { data: &[1, 2, 3], seq: 42, whispering: true });
    let (uuid, plain) = open_client(&KEY, &datagram);
    assert_eq!(uuid, player);
    let mut r = ServerReader::new(&plain);
    assert_eq!(r.u8(), 0x01);
    assert_eq!(r.bytes(), &[1, 2, 3]);
    assert_eq!(r.i64(), 42);
    assert_eq!(r.u8(), 1);
    assert_eq!(r.remaining(), 0);
}

#[test]
fn authenticate_is_raw_secret_without_length() {
    let player = Uuid::from_u128(9);
    let datagram = udp::encode_client(&cipher(), player, &ClientPacket::Authenticate { player, secret: Secret::new(KEY) });
    let (_, plain) = open_client(&KEY, &datagram);
    let mut expected = vec![0x05];
    expected.extend(player.as_u128().to_be_bytes());
    expected.extend(KEY);
    assert_eq!(plain, expected);
}

#[test]
fn simple_packets_are_single_ids() {
    for (packet, id) in [(ClientPacket::KeepAlive, 0x08), (ClientPacket::ConnectionCheck, 0x09)] {
        let (_, plain) = open_client(&KEY, &udp::encode_client(&cipher(), Uuid::nil(), &packet));
        assert_eq!(plain, [id]);
    }
}

#[test]
fn ping_and_player_list_layout() {
    let id = Uuid::from_u128(3);
    let (_, plain) = open_client(&KEY, &udp::encode_client(&cipher(), Uuid::nil(), &ClientPacket::Ping { id, timestamp: 77 }));
    let mut r = ServerReader::new(&plain);
    assert_eq!((r.u8(), r.uuid(), r.i64()), (0x07, id, 77));

    let list = vec![Uuid::from_u128(1), Uuid::from_u128(2)];
    let (_, plain) = open_client(&KEY, &udp::encode_client(&cipher(), Uuid::nil(), &ClientPacket::PlayerList(&list)));
    let mut r = ServerReader::new(&plain);
    assert_eq!((r.u8(), r.varint(), r.uuid(), r.uuid()), (0x0B, 2, list[0], list[1]));
}

#[test]
fn decodes_server_player_sound() {
    let sender = Uuid::from_u128(0xAB);
    let mut datagram = server_datagram(&KEY, &player_sound(sender, &[9, 9], 5, 48.0, true));
    assert_eq!(
        udp::decode_server(&cipher(), &mut datagram).unwrap(),
        Some(ServerPacket::PlayerSound { sender, data: vec![9, 9], seq: 5, distance: 48.0, whispering: true })
    );
}

#[test]
fn decodes_server_group_sound_and_control_ids() {
    let sender = Uuid::from_u128(0xCD);
    let mut datagram = server_datagram(&KEY, &group_sound(sender, &[4], 8));
    assert_eq!(udp::decode_server(&cipher(), &mut datagram).unwrap(), Some(ServerPacket::GroupSound { sender, data: vec![4], seq: 8 }));
    for (id, packet) in [(0x06, ServerPacket::AuthenticateAck), (0x0A, ServerPacket::ConnectionCheckAck), (0x08, ServerPacket::KeepAlive)] {
        let mut datagram = server_datagram(&KEY, &[id]);
        assert_eq!(udp::decode_server(&cipher(), &mut datagram).unwrap(), Some(packet));
    }
    let mut unknown = server_datagram(&KEY, &[0x7F]);
    assert_eq!(udp::decode_server(&cipher(), &mut unknown).unwrap(), None);
}

#[test]
fn server_datagram_with_wrong_key_is_an_error() {
    let mut datagram = server_datagram(b"fedcba9876543210", &[0x08]);
    assert_eq!(udp::decode_server(&cipher(), &mut datagram), Err(WireError::Crypto));
    let mut garbage = vec![0x00, 0x01];
    assert_eq!(udp::decode_server(&cipher(), &mut garbage), Err(WireError::Invalid));
}

#[test]
fn oversized_opus_is_rejected() {
    let mut datagram = server_datagram(&KEY, &player_sound(Uuid::nil(), &[0; udp::MAX_OPUS + 1], 0, 0.0, false));
    assert_eq!(udp::decode_server(&cipher(), &mut datagram), Err(WireError::TooLong));
}

#[test]
fn secret_debug_never_shows_bytes() {
    let shown = format!("{:?}", Secret::new(KEY));
    assert!(!shown.contains("48") && !shown.contains("0123"), "{shown}");
}
