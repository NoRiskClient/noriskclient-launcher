#![cfg(windows)]

use norisk_capture::ipc::*;
use norisk_ipc::CaptureToLauncher;
use norisk_ipc::LauncherToCapture;
use norisk_ipc::decode_line;

fn protocol_error(line: &str) -> norisk_ipc::CaptureError {
    let error = decode_line::<LauncherToCapture>(line).expect_err("the line should not decode");
    match refusal(&error) {
        CaptureToLauncher::Error(error) => error,
        other => panic!("expected an error back, got {other:?}"),
    }
}

#[test]
fn a_request_the_engine_does_not_know_is_answered_rather_than_swallowed() {
    let error = protocol_error(r#"{"type":"no_such_request"}"#);
    assert_eq!(error.code, norisk_ipc::ErrorCode::Protocol);
    assert!(error.recoverable, "one unreadable request must not take the engine down");
    assert!(error.message.contains("no_such_request"), "{}", error.message);
}

#[test]
fn a_broken_line_is_answered_too() {
    let error = protocol_error("{not json");
    assert_eq!(error.code, norisk_ipc::ErrorCode::Protocol);
    assert!(error.message.contains("Restart the launcher"), "{}", error.message);
}
