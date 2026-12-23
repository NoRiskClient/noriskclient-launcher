use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::sync::mpsc::{channel, Receiver};
use std::time::Duration;

use norisk_share::RemoteWatch;

const TLS_HANDSHAKE: u8 = 0x16;

struct Request {
    line: String,
    authorization: String,
    body: String,
}

fn server(status: &'static str, body: &'static str) -> (String, Receiver<Request>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let (seen, requests) = channel();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut head: Vec<String> = Vec::new();
            loop {
                let mut line = String::new();
                reader.read_line(&mut line).unwrap();
                if line.trim().is_empty() {
                    break;
                }
                head.push(line.trim().to_owned());
            }
            let header = |name: &str| head.iter().find_map(|l| l.to_lowercase().starts_with(name).then(|| l[name.len()..].trim().to_owned())).unwrap_or_default();
            let mut sent = vec![0; header("content-length:").parse().unwrap_or(0)];
            reader.read_exact(&mut sent).unwrap();
            write!(stream, "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
            let request = Request { line: head[0].clone(), authorization: header("authorization:"), body: String::from_utf8(sent).unwrap() };
            if seen.send(request).is_err() {
                return;
            }
        }
    });
    (url, requests)
}

#[test]
fn a_remote_watch_passes_the_offer_on_and_leaves_when_dropped() {
    let (url, requests) = server("200 OK", r#"{"type":"answer","sdp":"v=0 answer"}"#);
    let (watch, answer) = RemoteWatch::open(&url, "room", "secret", "v=0 offer").unwrap();
    assert_eq!(answer, "v=0 answer");
    let offer = requests.recv().unwrap();
    assert_eq!(offer.line, "POST /share/room/offer?role=watch HTTP/1.1");
    assert_eq!(offer.authorization, "Bearer secret");
    assert_eq!(serde_json::from_str::<serde_json::Value>(&offer.body).unwrap(), serde_json::json!({ "type": "offer", "sdp": "v=0 offer" }));
    assert!(requests.try_recv().is_err());

    drop(watch);
    let leave = requests.recv_timeout(Duration::from_secs(5)).unwrap();
    assert_eq!(leave.line, "POST /share/room/leave?role=watch HTTP/1.1");
    assert_eq!(leave.authorization, "Bearer secret");
}

#[test]
fn a_refused_offer_names_the_status_and_leaves_nothing_open() {
    let (url, requests) = server("503 Service Unavailable", "{}");
    let error = RemoteWatch::open(&url, "room", "secret", "v=0").err().unwrap();
    assert_eq!(error, "share server answered 503");
    requests.recv().unwrap();
    assert!(requests.recv_timeout(Duration::from_millis(200)).is_err());
}

#[test]
fn an_https_share_server_is_greeted_with_tls() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("https://{}", listener.local_addr().unwrap());
    let greeted = std::thread::spawn(move || {
        let mut first = [0];
        listener.accept().unwrap().0.read_exact(&mut first).unwrap();
        first[0]
    });
    assert!(RemoteWatch::open(&url, "room", "secret", "v=0").is_err());
    assert_eq!(greeted.join().unwrap(), TLS_HANDSHAKE);
}

#[test]
fn a_redirect_is_not_followed() {
    let (target, requests) = server("200 OK", r#"{"type":"answer","sdp":"v=0 answer"}"#);
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        let mut stream = listener.accept().unwrap().0;
        let _ = stream.read(&mut [0; 4096]);
        let _ = write!(stream, "HTTP/1.1 302 Found\r\nLocation: {target}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
    });
    assert!(RemoteWatch::open(&url, "room", "secret", "v=0").is_err());
    assert!(requests.recv_timeout(Duration::from_millis(200)).is_err());
}

#[test]
fn an_endless_answer_is_cut_off() {
    let long: &'static str = Box::leak(format!(r#"{{"type":"answer","sdp":"{}"}}"#, "a".repeat(300 * 1024)).into_boxed_str());
    let (url, _requests) = server("200 OK", long);
    assert!(RemoteWatch::open(&url, "room", "secret", "v=0").is_err());
}
