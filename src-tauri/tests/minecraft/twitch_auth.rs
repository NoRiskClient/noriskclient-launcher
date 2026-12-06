use noriskclient_launcher_v3_lib::minecraft::auth::twitch_auth::*;
use chrono::Duration;
use chrono::Utc;
use reqwest::StatusCode;

#[test]
fn keeps_only_known_scopes_in_canonical_order() {
    let selected = vec!["bits:read".to_string(), "user:write:chat".to_string()];
    assert_eq!(requested_scopes(&selected).unwrap(), "user:write:chat bits:read");
    assert_eq!(requested_scopes(&[]).unwrap(), "");
}

#[test]
fn rejects_scopes_we_never_offer() {
    assert!(requested_scopes(&["channel:manage:raids".to_string()]).is_err());
}

#[test]
fn invalid_refresh_token_is_terminal() {
    assert!(is_terminal_refresh_failure(
        StatusCode::BAD_REQUEST,
        "Invalid refresh token"
    ));
}

#[test]
fn rate_limit_is_not_terminal() {
    assert!(!is_terminal_refresh_failure(
        StatusCode::TOO_MANY_REQUESTS,
        "Too many requests"
    ));
}

#[test]
fn server_error_is_not_terminal() {
    assert!(!is_terminal_refresh_failure(
        StatusCode::INTERNAL_SERVER_ERROR,
        "Internal server error"
    ));
    assert!(!is_terminal_refresh_failure(
        StatusCode::SERVICE_UNAVAILABLE,
        "Service unavailable"
    ));
}

#[test]
fn unrecognised_client_error_is_not_terminal() {
    assert!(!is_terminal_refresh_failure(
        StatusCode::BAD_REQUEST,
        "Something we have never seen before"
    ));
}

fn token_expiring_in(minutes: i64) -> TwitchToken {
    TwitchToken {
        access_token: "a".to_string(),
        refresh_token: "r".to_string(),
        expires: Utc::now() + Duration::minutes(minutes),
        scopes: Vec::new(),
    }
}

#[test]
fn refreshes_shortly_before_expiry() {
    assert!(token_expiring_in(10).needs_refresh());
    assert!(token_expiring_in(-1).needs_refresh());
}

#[test]
fn keeps_a_token_with_time_left() {
    assert!(!token_expiring_in(60).needs_refresh());
}
