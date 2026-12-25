use base64::Engine;
use futures_util::{SinkExt, StreamExt};
use norisk_voice::control::GatewayTransport;
use noriskclient_launcher_v3_lib::error::{AppError, Result};
use noriskclient_launcher_v3_lib::live::connection::{LiveAccess, LiveConnection, LiveEvents, LiveTarget};
use serde_json::Value;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::net::TcpListener;
use tokio::sync::mpsc;
use tokio_tungstenite::tungstenite::handshake::server::{Request, Response};
use tokio_tungstenite::tungstenite::protocol::frame::coding::CloseCode;
use tokio_tungstenite::tungstenite::protocol::CloseFrame;
use tokio_tungstenite::tungstenite::Message;

#[derive(Default, Clone)]
struct Recorded(Arc<Mutex<Vec<String>>>, Arc<Mutex<Vec<Vec<u8>>>>, Arc<Mutex<usize>>, Arc<Mutex<usize>>);

impl LiveEvents for Recorded {
    fn emit(&self, event: &str, _payload: Value) {
        self.0.lock().unwrap().push(event.to_string());
    }

    fn voice(&self, body: Vec<u8>) {
        self.1.lock().unwrap().push(body);
    }

    fn connected(&self) {
        *self.2.lock().unwrap() += 1;
    }

    fn signed_out(&self) {
        *self.3.lock().unwrap() += 1;
    }
}

impl Recorded {
    fn has(&self, event: &str) -> bool {
        self.0.lock().unwrap().iter().any(|seen| seen == event)
    }
}

struct Access {
    address: Option<String>,
    asked: AtomicUsize,
}

impl LiveAccess for Access {
    async fn target(&self, fresh_token: bool) -> Result<Option<LiveTarget>> {
        let attempt = self.asked.fetch_add(1, Ordering::SeqCst);
        let token = if fresh_token { format!("token-{attempt}-fresh") } else { format!("token-{attempt}") };
        Ok(self.address.clone().map(|url| LiveTarget { url, token }))
    }
}

enum Seen {
    Connected(String),
    Frame(String),
    Binary(Vec<u8>),
    Closed,
}

async fn fake_gateway(script: impl Fn(usize) -> Vec<Message> + Send + Sync + 'static) -> (String, mpsc::UnboundedReceiver<Seen>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = format!("ws://{}/launcher/ws?uuid=x", listener.local_addr().unwrap());
    let (seen, events) = mpsc::unbounded_channel();
    let script = Arc::new(script);
    tokio::spawn(async move {
        let mut connection = 0;
        while let Ok((stream, _)) = listener.accept().await {
            let seen = seen.clone();
            let script = script.clone();
            let index = connection;
            connection += 1;
            tokio::spawn(async move {
                let mut header = String::new();
                let socket = tokio_tungstenite::accept_hdr_async(stream, |request: &Request, response: Response| {
                    header = request.headers().get("authorization").and_then(|v| v.to_str().ok()).unwrap_or_default().to_string();
                    Ok(response)
                })
                .await
                .unwrap();
                let _ = seen.send(Seen::Connected(header));
                let (mut write, mut read) = socket.split();
                for message in script(index) {
                    let _ = write.send(message).await;
                }
                while let Some(Ok(message)) = read.next().await {
                    match message {
                        Message::Text(text) => {
                            let _ = seen.send(Seen::Frame(text.to_string()));
                        }
                        Message::Binary(data) => {
                            let _ = seen.send(Seen::Binary(data.to_vec()));
                        }
                        Message::Close(_) => break,
                        _ => {}
                    }
                }
                let _ = seen.send(Seen::Closed);
            });
        }
    });
    (address, events)
}

async fn next(events: &mut mpsc::UnboundedReceiver<Seen>) -> Seen {
    tokio::time::timeout(Duration::from_secs(5), events.recv()).await.expect("gateway saw nothing").unwrap()
}

async fn eventually(check: impl Fn() -> bool) {
    for _ in 0..100 {
        if check() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("condition never became true");
}

fn access(address: Option<String>) -> Arc<Access> {
    Arc::new(Access { address, asked: AtomicUsize::new(0) })
}

#[tokio::test]
async fn the_token_travels_as_a_bearer_header_and_events_reach_the_app() {
    let (address, mut gateway) =
        fake_gateway(|_| vec![Message::Text(r#"nrc_chat:message 15 {"id":"m1","chatId":"c1","senderId":"26a4fcde-de39-4ff0-8ea1-786582b7d8ee","createdAt":1}"#.into())]).await;
    let recorded = Recorded::default();
    let live = LiveConnection::default();

    assert!(live.connect(recorded.clone(), access(Some(address))).await.unwrap());

    match next(&mut gateway).await {
        Seen::Connected(header) => assert_eq!(header, "Bearer token-0"),
        _ => panic!("expected a connection"),
    }
    eventually(|| recorded.has("live:connected") && recorded.has("chat:message_received")).await;
    assert!(live.is_connected().await);
}

#[tokio::test]
async fn typing_is_sent_to_the_gateway() {
    let (address, mut gateway) = fake_gateway(|_| vec![]).await;
    let live = LiveConnection::default();
    live.connect(Recorded::default(), access(Some(address))).await.unwrap();
    let _ = next(&mut gateway).await;

    live.send_typing("c1".to_string()).await.unwrap();

    match next(&mut gateway).await {
        Seen::Frame(frame) => assert!(frame.starts_with("nrc_chat:typing ") && frame.contains(r#""chatId":"c1""#)),
        _ => panic!("expected the typing frame"),
    }
}

#[tokio::test]
async fn an_expired_token_reconnects_right_away_with_a_fresh_one() {
    let (address, mut gateway) = fake_gateway(|index| {
        if index == 0 {
            vec![Message::Close(Some(CloseFrame { code: CloseCode::Policy, reason: "token_expired".into() }))]
        } else {
            vec![]
        }
    })
    .await;
    let live = LiveConnection::default();
    live.connect(Recorded::default(), access(Some(address))).await.unwrap();

    let first = next(&mut gateway).await;
    assert!(matches!(first, Seen::Connected(ref header) if header == "Bearer token-0"));
    loop {
        if let Seen::Connected(header) = next(&mut gateway).await {
            assert_eq!(header, "Bearer token-1-fresh");
            break;
        }
    }
}

#[tokio::test]
async fn disconnecting_closes_the_socket() {
    let (address, mut gateway) = fake_gateway(|_| vec![]).await;
    let live = LiveConnection::default();
    live.connect(Recorded::default(), access(Some(address))).await.unwrap();
    let _ = next(&mut gateway).await;

    live.disconnect().await;

    assert!(matches!(next(&mut gateway).await, Seen::Closed));
    assert!(!live.is_connected().await);
}

#[tokio::test]
async fn without_a_target_nothing_connects() {
    let live = LiveConnection::default();
    assert!(!live.connect(Recorded::default(), access(None)).await.unwrap());
    assert!(!live.is_connected().await);
}

#[tokio::test]
async fn switching_accounts_moves_the_connection_to_the_new_account() {
    let (address, mut gateway) = fake_gateway(|_| vec![]).await;
    let live = LiveConnection::default();
    live.connect(Recorded::default(), access(Some(format!("{address}&account=a")))).await.unwrap();
    assert!(matches!(next(&mut gateway).await, Seen::Connected(_)));

    let second = Arc::new(Access { address: Some(format!("{address}&account=b")), asked: AtomicUsize::new(7) });
    live.connect(Recorded::default(), second).await.unwrap();

    let mut saw_old_closed = false;
    let mut saw_new = false;
    while !(saw_old_closed && saw_new) {
        match next(&mut gateway).await {
            Seen::Closed => saw_old_closed = true,
            Seen::Connected(header) => {
                assert_eq!(header, "Bearer token-7");
                saw_new = true;
            }
            Seen::Frame(_) | Seen::Binary(_) => {}
        }
    }
}

#[tokio::test]
async fn the_old_account_no_longer_reaches_the_app_after_a_switch() {
    let (address, mut gateway) = fake_gateway(|_| vec![]).await;
    let old = Recorded::default();
    let live = LiveConnection::default();
    live.connect(old.clone(), access(Some(format!("{address}&account=a")))).await.unwrap();
    let _ = next(&mut gateway).await;
    eventually(|| old.has("live:connected")).await;

    live.connect(Recorded::default(), access(Some(format!("{address}&account=b")))).await.unwrap();
    tokio::time::sleep(Duration::from_millis(200)).await;

    assert!(!old.has("live:disconnected"));
}

#[tokio::test]
async fn connecting_again_with_the_same_account_keeps_the_socket() {
    let (address, mut gateway) = fake_gateway(|_| vec![]).await;
    let live = LiveConnection::default();
    let same = access(Some(address));
    live.connect(Recorded::default(), same.clone()).await.unwrap();
    let _ = next(&mut gateway).await;

    live.connect(Recorded::default(), same).await.unwrap();

    assert!(tokio::time::timeout(Duration::from_millis(300), gateway.recv()).await.is_err());
}

#[tokio::test]
async fn leaving_experimental_mode_drops_the_connection_and_tells_the_app() {
    let (address, mut gateway) = fake_gateway(|_| vec![]).await;
    let live = LiveConnection::default();
    live.connect(Recorded::default(), access(Some(address))).await.unwrap();
    let _ = next(&mut gateway).await;

    let app = Recorded::default();
    assert!(!live.connect(app.clone(), access(None)).await.unwrap());

    assert!(matches!(next(&mut gateway).await, Seen::Closed));
    assert!(app.has("live:disconnected"));
    assert!(!live.is_connected().await);
    assert_eq!(*app.3.lock().unwrap(), 1, "voice hangs up when nobody is signed in any more");
}

struct SignInFails;

impl LiveAccess for SignInFails {
    async fn target(&self, _fresh_token: bool) -> Result<Option<LiveTarget>> {
        Err(AppError::NoCredentialsError)
    }
}

#[tokio::test]
async fn a_failed_sign_in_on_the_new_backend_still_leaves_the_old_one() {
    let (address, mut gateway) = fake_gateway(|_| vec![]).await;
    let live = LiveConnection::default();
    live.connect(Recorded::default(), access(Some(address))).await.unwrap();
    let _ = next(&mut gateway).await;

    let app = Recorded::default();
    assert!(live.reconnect(app.clone(), Arc::new(SignInFails)).await.is_err());

    assert!(matches!(next(&mut gateway).await, Seen::Closed));
    assert!(app.has("live:disconnected"));
    assert!(!live.is_connected().await);
}

#[tokio::test]
async fn voice_frames_from_the_gateway_reach_the_voice_module_and_not_the_app_events() {
    let body = vec![1u8, 2, 3];
    let text = format!("nrc_voice:svc {}", base64::engine::general_purpose::STANDARD.encode(&body));
    let (address, _gateway) = fake_gateway(move |_| vec![Message::Text(text.clone().into())]).await;
    let recorded = Recorded::default();
    let live = LiveConnection::default();
    live.connect(recorded.clone(), access(Some(address))).await.unwrap();

    eventually(|| recorded.1.lock().unwrap().as_slice() == [vec![1u8, 2, 3]]).await;
    assert_eq!(*recorded.0.lock().unwrap(), vec!["live:connected".to_string()]);
}

#[tokio::test]
async fn voice_frames_are_sent_as_binary() {
    let (address, mut gateway) = fake_gateway(|_| vec![]).await;
    let live = LiveConnection::default();
    assert!(!live.send_binary(vec![9]), "nothing to send through before connecting");
    live.connect(Recorded::default(), access(Some(address))).await.unwrap();
    let _ = next(&mut gateway).await;

    assert!(live.send_binary(vec![9, 8]));

    match next(&mut gateway).await {
        Seen::Binary(data) => assert_eq!(data, vec![9, 8]),
        _ => panic!("expected the binary voice frame"),
    }
}

#[tokio::test]
async fn every_reconnect_tells_voice_so_it_can_rejoin() {
    let (address, _gateway) = fake_gateway(|index| {
        if index == 0 {
            vec![Message::Close(Some(CloseFrame { code: CloseCode::Policy, reason: "token_expired".into() }))]
        } else {
            vec![]
        }
    })
    .await;
    let recorded = Recorded::default();
    let live = LiveConnection::default();
    live.connect(recorded.clone(), access(Some(address))).await.unwrap();

    eventually(|| *recorded.2.lock().unwrap() == 2).await;
}

#[tokio::test]
async fn connecting_again_while_waiting_for_the_next_try_does_not_wait() {
    let closed = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = closed.local_addr().unwrap().port();
    drop(closed);
    let same = access(Some(format!("ws://127.0.0.1:{port}/launcher/ws")));
    let live = LiveConnection::default();
    let app = Recorded::default();
    live.connect(app.clone(), same.clone()).await.unwrap();
    tokio::time::sleep(Duration::from_millis(3_300)).await;
    let _back = tokio::spawn(async move {
        let listener = TcpListener::bind(("127.0.0.1", port)).await.unwrap();
        let (stream, _) = listener.accept().await.unwrap();
        let mut socket = tokio_tungstenite::accept_async(stream).await.unwrap();
        while socket.next().await.is_some() {}
    });
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert!(!live.is_connected().await);

    live.connect(app.clone(), same).await.unwrap();

    eventually(|| app.has("live:connected")).await;
}
