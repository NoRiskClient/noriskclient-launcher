mod support;

use norisk_voice::session::{Session, SessionConfig, SessionEvent};
use norisk_voice::wire::crypto::Secret;
use std::net::SocketAddr;
use std::time::Duration;
use support::*;
use tokio::net::UdpSocket;
use tokio::time::timeout;
use uuid::Uuid;

const PLAYER: Uuid = Uuid::from_u128(0x42);
const WAIT: Duration = Duration::from_secs(3);

struct FakeServer {
    socket: UdpSocket,
}

impl FakeServer {
    async fn new() -> Self {
        Self { socket: UdpSocket::bind("127.0.0.1:0").await.unwrap() }
    }
    fn addr(&self) -> SocketAddr {
        self.socket.local_addr().unwrap()
    }
    async fn recv(&self) -> (SocketAddr, Vec<u8>) {
        let mut buf = vec![0; 4096];
        let (n, from) = timeout(WAIT, self.socket.recv_from(&mut buf)).await.expect("client sent nothing").unwrap();
        let (player, plain) = open_client(&KEY, &buf[..n]);
        assert_eq!(player, PLAYER);
        (from, plain)
    }
    async fn recv_id(&self, id: u8) -> (SocketAddr, Vec<u8>) {
        loop {
            let (from, plain) = self.recv().await;
            if plain[0] == id {
                return (from, plain);
            }
        }
    }
    async fn send(&self, to: SocketAddr, plain: &[u8]) {
        self.socket.send_to(&server_datagram(&KEY, plain), to).await.unwrap();
    }
    async fn handshake(&self) -> SocketAddr {
        let (from, auth) = self.recv_id(0x05).await;
        assert_eq!(&auth[17..], &KEY);
        self.send(from, &[0x06]).await;
        let (from, _) = self.recv_id(0x09).await;
        self.send(from, &[0x0A]).await;
        from
    }
}

fn config(server: SocketAddr) -> SessionConfig {
    let mut cfg = SessionConfig::new(server.to_string(), PLAYER, Secret::new(KEY));
    cfg.keep_alive = Duration::from_millis(50);
    cfg.retry_interval = Duration::from_millis(30);
    cfg
}

async fn next_event(events: &mut tokio::sync::mpsc::Receiver<SessionEvent>) -> SessionEvent {
    timeout(WAIT, events.recv()).await.expect("no event").expect("session ended")
}

async fn connected(server: &FakeServer) -> (Session, tokio::sync::mpsc::Receiver<SessionEvent>, SocketAddr) {
    let (session, mut events) = Session::start(config(server.addr())).await.unwrap();
    let client = server.handshake().await;
    assert_eq!(next_event(&mut events).await, SessionEvent::Connected);
    (session, events, client)
}

#[tokio::test]
async fn authenticates_then_answers_keep_alive() {
    let server = FakeServer::new().await;
    let (_session, _events, client) = connected(&server).await;
    server.send(client, &[0x08]).await;
    let (_, plain) = server.recv_id(0x08).await;
    assert_eq!(plain, [0x08]);
}

#[tokio::test]
async fn retries_authentication_until_acknowledged() {
    let server = FakeServer::new().await;
    let (_session, _events) = Session::start(config(server.addr())).await.unwrap();
    server.recv_id(0x05).await;
    server.recv_id(0x05).await;
}

#[tokio::test]
async fn mic_frames_carry_increasing_sequence_numbers() {
    let server = FakeServer::new().await;
    let (session, _events, _) = connected(&server).await;
    session.send_mic(vec![1, 2], false);
    session.send_mic(vec![3], true);
    for (seq, data, whisper) in [(0i64, vec![1u8, 2], 0u8), (1, vec![3], 1)] {
        let (_, plain) = server.recv_id(0x01).await;
        let mut r = ServerReader::new(&plain);
        r.u8();
        assert_eq!(r.bytes(), &data[..]);
        assert_eq!(r.i64(), seq);
        assert_eq!(r.u8(), whisper);
    }
}

#[tokio::test]
async fn mic_before_connection_is_dropped() {
    let server = FakeServer::new().await;
    let (session, mut events) = Session::start(config(server.addr())).await.unwrap();
    session.send_mic(vec![9], false);
    let client = server.handshake().await;
    assert_eq!(next_event(&mut events).await, SessionEvent::Connected);
    session.send_mic(vec![1], false);
    let (_, plain) = server.recv_id(0x01).await;
    assert_eq!(ServerReader::new(&plain[1..]).bytes(), &[1]);
    let _ = client;
}

#[tokio::test]
async fn delivers_incoming_audio() {
    let server = FakeServer::new().await;
    let (_session, mut events, client) = connected(&server).await;
    let speaker = Uuid::from_u128(7);
    server.send(client, &player_sound(speaker, &[5, 5], 3, 32.0, false)).await;
    server.send(client, &group_sound(speaker, &[6], 4)).await;
    let SessionEvent::Audio(a) = next_event(&mut events).await else { panic!() };
    assert_eq!((a.sender, a.seq, a.data.clone(), a.distance, a.group), (speaker, 3, vec![5, 5], Some(32.0), false));
    let SessionEvent::Audio(b) = next_event(&mut events).await else { panic!() };
    assert_eq!((b.seq, b.distance, b.group), (4, None, true));
}

#[tokio::test]
async fn ignores_datagrams_with_wrong_key() {
    let server = FakeServer::new().await;
    let (_session, mut events, client) = connected(&server).await;
    let bad = server_datagram(b"fedcba9876543210", &player_sound(Uuid::nil(), &[1], 0, 0.0, false));
    server.socket.send_to(&bad, client).await.unwrap();
    server.send(client, &group_sound(Uuid::from_u128(1), &[2], 0)).await;
    let SessionEvent::Audio(a) = next_event(&mut events).await else { panic!() };
    assert_eq!(a.data, vec![2]);
}

#[tokio::test]
async fn reconnect_authenticates_again_with_same_secret_from_new_socket() {
    let server = FakeServer::new().await;
    let (session, mut events, client) = connected(&server).await;
    session.reconnect();
    assert_eq!(next_event(&mut events).await, SessionEvent::Reconnecting);
    let again = server.handshake().await;
    assert_ne!(again, client);
    assert_eq!(next_event(&mut events).await, SessionEvent::Connected);
}

#[tokio::test]
async fn silent_server_triggers_reconnect() {
    let server = FakeServer::new().await;
    let (_session, mut events, _) = connected(&server).await;
    assert_eq!(next_event(&mut events).await, SessionEvent::Reconnecting);
    server.handshake().await;
    assert_eq!(next_event(&mut events).await, SessionEvent::Connected);
}

#[tokio::test]
async fn ping_and_player_list_are_sent() {
    let server = FakeServer::new().await;
    let (session, _events, _) = connected(&server).await;
    session.ping();
    server.recv_id(0x07).await;
    session.send_player_list(vec![Uuid::from_u128(1)]);
    let (_, plain) = server.recv_id(0x0B).await;
    assert_eq!(plain.len(), 1 + 1 + 16);
}

#[tokio::test]
async fn close_ends_the_event_stream() {
    let server = FakeServer::new().await;
    let (session, mut events, _) = connected(&server).await;
    session.close();
    assert!(timeout(WAIT, async { while events.recv().await.is_some() {} }).await.is_ok());
}

#[tokio::test]
async fn keeps_answering_keep_alive_while_nobody_reads_audio() {
    let server = FakeServer::new().await;
    let (_session, _events, client) = connected(&server).await;
    let sender = Uuid::from_u128(7);
    for seq in 0..400 {
        server.send(client, &player_sound(sender, &[1, 2, 3], seq, 10.0, false)).await;
    }
    server.send(client, &[0x08]).await;
    let (_, plain) = server.recv_id(0x08).await;
    assert_eq!(plain, [0x08]);
}
