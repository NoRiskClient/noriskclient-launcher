#![cfg(any(windows, target_os = "linux"))]

use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use norisk_capture::edits::{cancel, export_gif, export_vertical, Emit};
use norisk_ipc::{CaptureToLauncher, ErrorCode, ExportGifRequest, ExportVerticalRequest};

const PATIENCE: Duration = Duration::from_secs(60);

fn listening() -> (Emit, Receiver<CaptureToLauncher>) {
    let (send, receive) = channel();
    let send = Mutex::new(send);
    let emit: Emit = Arc::new(move |event| {
        let _ = send.lock().unwrap().send(event);
    });
    (emit, receive)
}

fn result_of(events: &Receiver<CaptureToLauncher>) -> CaptureToLauncher {
    loop {
        match events.recv_timeout(PATIENCE).expect("the export never answered") {
            CaptureToLauncher::ExportProgress(_) => {}
            event => return event,
        }
    }
}

fn request(name: &str) -> ExportVerticalRequest {
    let destination = std::env::temp_dir().join(name);
    let _ = std::fs::remove_file(&destination);
    ExportVerticalRequest {
        source: std::env::var("NRC_TEST_CLIP").unwrap().into(),
        destination,
        shape: norisk_ipc::ClipShape::Original,
        ..Default::default()
    }
}

fn leftovers(destination: &Path) -> Vec<PathBuf> {
    let name = destination.file_stem().unwrap().to_string_lossy().into_owned();
    std::fs::read_dir(destination.parent().unwrap())
        .unwrap()
        .filter_map(|entry| Some(entry.ok()?.path()))
        .filter(|path| path.file_name().is_some_and(|file| file.to_string_lossy().starts_with(&name)))
        .collect()
}

#[test]
fn an_export_that_cannot_read_its_clip_answers_with_an_error() {
    let (emit, events) = listening();
    export_vertical(
        emit,
        ExportVerticalRequest {
            source: "/nowhere/at/all.mp4".into(),
            destination: std::env::temp_dir().join("nrc-edit-missing.mp4"),
            ..Default::default()
        },
    );
    let CaptureToLauncher::Error(error) = result_of(&events) else {
        panic!("a missing clip was exported");
    };
    assert_eq!(error.code, ErrorCode::ClipWrite);
}

#[test]
fn cancelling_something_unknown_does_nothing() {
    cancel(Path::new("/nowhere/at/all.mp4"));
}

#[test]
#[ignore = "needs a real clip in NRC_TEST_CLIP"]
fn a_cancelled_export_stops_early_says_so_and_leaves_nothing_behind() {
    let (emit, events) = listening();
    let request = request("nrc-edit-cancelled.mp4");
    let destination = request.destination.clone();
    export_vertical(emit, request);

    let CaptureToLauncher::ExportProgress(_) = events.recv_timeout(PATIENCE).unwrap() else {
        panic!("the export was over before it could be cancelled");
    };
    cancel(&destination);

    let CaptureToLauncher::ExportCancelled(cancelled) = result_of(&events) else {
        panic!("the export was not cancelled");
    };
    assert_eq!(cancelled.destination, destination);
    assert_eq!(leftovers(&destination), Vec::<PathBuf>::new());
}

#[test]
#[ignore = "needs a real clip in NRC_TEST_CLIP"]
fn an_export_still_in_line_can_be_cancelled_without_waiting() {
    let (first_emit, first) = listening();
    export_vertical(first_emit, request("nrc-edit-first.mp4"));
    let CaptureToLauncher::ExportProgress(_) = first.recv_timeout(PATIENCE).unwrap() else {
        panic!("the first export did not start");
    };

    let (emit, events) = listening();
    let waiting = request("nrc-edit-waiting.mp4");
    let destination = waiting.destination.clone();
    export_vertical(emit, waiting);
    cancel(&destination);

    assert!(matches!(result_of(&events), CaptureToLauncher::ExportCancelled(_)));
    assert!(!matches!(first.try_recv(), Ok(CaptureToLauncher::ClipExported(_))));
    assert!(matches!(result_of(&first), CaptureToLauncher::ClipExported(_)));
}

#[test]
#[ignore = "needs a real clip in NRC_TEST_CLIP"]
fn a_size_limit_is_kept_and_an_impossible_one_is_named() {
    let (emit, events) = listening();
    for limit in [12_000_000u64, 4_000_000] {
        export_vertical(
            emit.clone(),
            ExportVerticalRequest {
                max_bytes: Some(limit),
                ..request(&format!("nrc-edit-limit-{limit}.mp4"))
            },
        );
        let CaptureToLauncher::ClipExported(exported) = result_of(&events) else {
            panic!("the clip did not fit into {limit}");
        };
        println!("{limit}: {} bytes", exported.size_bytes);
        assert!(exported.size_bytes <= limit, "{} of {limit} bytes", exported.size_bytes);
        assert!(exported.size_bytes > limit / 2, "only {} of {limit} bytes used", exported.size_bytes);
    }

    let impossible = ExportVerticalRequest {
        max_bytes: Some(300_000),
        ..request("nrc-edit-impossible.mp4")
    };
    let destination = impossible.destination.clone();
    export_vertical(emit, impossible);
    let CaptureToLauncher::Error(error) = result_of(&events) else {
        panic!("300 kB held fourteen seconds");
    };
    assert_eq!(error.code, ErrorCode::ClipTooLarge);
    assert!(leftovers(&destination).is_empty());
}

#[test]
#[ignore = "needs a real clip in NRC_TEST_CLIP"]
fn a_gif_carries_the_cut_and_the_shape() {
    let (emit, events) = listening();
    let edit = ExportVerticalRequest {
        shape: norisk_ipc::ClipShape::Square,
        start_seconds: Some(2.0),
        end_seconds: Some(7.0),
        removed: vec![norisk_ipc::Span { start_seconds: 3.0, end_seconds: 5.0 }],
        ..request("nrc-edit-cut.gif")
    };
    export_gif(
        emit,
        ExportGifRequest {
            source: edit.source.clone(),
            destination: edit.destination.clone(),
            edit: Some(Box::new(edit)),
        },
    );
    let CaptureToLauncher::GifExported(gif) = result_of(&events) else {
        panic!("no GIF came back");
    };
    println!("{gif:?}");
    assert_eq!((gif.width, gif.height), (400, 400));
    assert!((gif.duration_seconds - 3.0).abs() < 0.2, "{} s", gif.duration_seconds);
    assert!(!gif.truncated);
    assert_eq!(gif.source, PathBuf::from(std::env::var("NRC_TEST_CLIP").unwrap()));
}

#[test]
#[ignore = "needs a real clip in NRC_TEST_CLIP"]
fn a_song_that_cannot_be_read_is_named_and_leaves_nothing_behind() {
    let (emit, events) = listening();
    let mut request = request("nrc-edit-songless.mp4");
    let destination = request.destination.clone();
    request.music = Some(norisk_ipc::MusicTrack {
        path: "/nowhere/at/all.mp3".into(),
        from_seconds: 0.0,
        volume: 100,
        fade_seconds: 0.0,
    });
    export_vertical(emit, request);
    let CaptureToLauncher::Error(error) = result_of(&events) else {
        panic!("a clip was saved without its song");
    };
    assert_eq!(error.code, ErrorCode::MediaUnreadable);
    assert_eq!(leftovers(&destination), Vec::<PathBuf>::new());
}
