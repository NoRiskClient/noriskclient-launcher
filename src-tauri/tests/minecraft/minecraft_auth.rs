use noriskclient_launcher_v3_lib::error::AppError;
use noriskclient_launcher_v3_lib::minecraft::auth::minecraft_auth::*;
use reqwest::StatusCode;

fn deserialize_failure(status: StatusCode) -> AppError {
    deserialize_failure_at(MinecraftAuthStep::RefreshOAuthToken, status)
}

fn deserialize_failure_at(step: MinecraftAuthStep, status: StatusCode) -> AppError {
    let source = serde_json::from_str::<serde_json::Value>("<html>login</html>").unwrap_err();
    AppError::MinecraftAuthenticationError(MinecraftAuthenticationError::DeserializeResponse {
        step,
        raw: "<html>login</html>".to_string(),
        source,
        status_code: status,
    })
}

#[test]
fn keeps_cached_credentials_on_captive_portal_body() {
    assert!(keep_cached_credentials_reason(&deserialize_failure(StatusCode::OK)).is_some());
}

#[test]
fn keeps_cached_credentials_on_rate_limit_and_server_errors() {
    assert!(
        keep_cached_credentials_reason(&deserialize_failure(StatusCode::TOO_MANY_REQUESTS))
            .is_some()
    );
    assert!(keep_cached_credentials_reason(&deserialize_failure(
        StatusCode::INTERNAL_SERVER_ERROR
    ))
    .is_some());
    assert!(
        keep_cached_credentials_reason(&deserialize_failure(StatusCode::BAD_GATEWAY)).is_some()
    );
}

#[test]
fn a_rate_limit_pauses_the_token_refresh_for_minutes() {
    let limited = deserialize_failure_at(MinecraftAuthStep::MinecraftToken, StatusCode::TOO_MANY_REQUESTS);
    assert!(refresh_pause(&limited).as_secs() >= 60);
    assert!(refresh_pause(&deserialize_failure(StatusCode::BAD_GATEWAY)).as_secs() < 60);
}

#[test]
fn does_not_mask_real_auth_rejections() {
    assert!(
        keep_cached_credentials_reason(&deserialize_failure(StatusCode::BAD_REQUEST)).is_none()
    );
    assert!(
        keep_cached_credentials_reason(&deserialize_failure(StatusCode::UNAUTHORIZED)).is_none()
    );
    assert!(keep_cached_credentials_reason(&deserialize_failure(StatusCode::FORBIDDEN)).is_none());
}

#[test]
fn ignores_unrelated_errors() {
    assert!(keep_cached_credentials_reason(&AppError::NoCredentialsError).is_none());
    assert!(keep_cached_credentials_reason(&AppError::Other("boom".to_string())).is_none());
}

#[test]
fn does_not_treat_request_error_as_unreachable() {
    assert!(keep_cached_credentials_reason(&AppError::RequestError(
        "Request failed with status 401 Unauthorized".to_string()
    ))
    .is_none());
}

#[test]
fn offline_toast_only_on_true_unreachable() {
    assert!(!is_offline_error(&deserialize_failure(StatusCode::OK)));
    assert!(!is_offline_error(&deserialize_failure(
        StatusCode::TOO_MANY_REQUESTS
    )));
    assert!(!is_offline_error(&deserialize_failure(
        StatusCode::INTERNAL_SERVER_ERROR
    )));
    assert!(!is_offline_error(&deserialize_failure(
        StatusCode::BAD_REQUEST
    )));
    assert!(!is_offline_error(&AppError::RequestError(
        "boom".to_string()
    )));
    assert!(!is_offline_error(&AppError::NoCredentialsError));
}

#[test]
fn transient_auth_failures_become_service_unavailable() {
    for status in [
        StatusCode::OK,
        StatusCode::TOO_MANY_REQUESTS,
        StatusCode::BAD_GATEWAY,
    ] {
        assert!(matches!(
            credentials_unavailable_error(&deserialize_failure(status)),
            AppError::AuthServiceUnavailable
        ));
    }
}

#[test]
fn rejected_or_unknown_auth_failures_stay_no_credentials() {
    for err in [
        deserialize_failure(StatusCode::BAD_REQUEST),
        deserialize_failure(StatusCode::UNAUTHORIZED),
        AppError::NoCredentialsError,
        AppError::Other("boom".to_string()),
    ] {
        assert!(matches!(
            credentials_unavailable_error(&err),
            AppError::NoCredentialsError
        ));
    }
}

#[tokio::test]
async fn unreachable_auth_host_becomes_service_unavailable() {
    let source = reqwest::Client::new()
        .get("http://127.0.0.1:1")
        .send()
        .await
        .unwrap_err();
    let err = AppError::MinecraftAuthenticationError(MinecraftAuthenticationError::Request {
        step: MinecraftAuthStep::RefreshOAuthToken,
        source,
    });
    assert!(matches!(
        credentials_unavailable_error(&err),
        AppError::AuthServiceUnavailable
    ));
}

#[test]
fn frontend_sees_distinct_error_kinds() {
    use noriskclient_launcher_v3_lib::error::CommandError;
    assert_eq!(
        CommandError::from(AppError::AuthServiceUnavailable).kind,
        "AuthServiceUnavailable"
    );
    assert_eq!(
        CommandError::from(AppError::NoCredentialsError).kind,
        "NoCredentialsError"
    );
}

#[test]
fn sign_ins_minecraft_does_not_accept_get_their_own_text() {
    use noriskclient_launcher_v3_lib::error::CommandError;
    let key = |step, status| CommandError::from(deserialize_failure_at(step, status)).translatable_key;
    assert_eq!(
        key(MinecraftAuthStep::MinecraftToken, StatusCode::FORBIDDEN).as_deref(),
        Some("auth.errors.minecraft_refused")
    );
    assert_eq!(
        key(MinecraftAuthStep::MinecraftToken, StatusCode::TOO_MANY_REQUESTS).as_deref(),
        Some("auth.errors.minecraft_rate_limited")
    );
    assert_eq!(key(MinecraftAuthStep::MinecraftToken, StatusCode::BAD_GATEWAY), None);
    assert_eq!(key(MinecraftAuthStep::RefreshOAuthToken, StatusCode::TOO_MANY_REQUESTS), None);
    assert_eq!(key(MinecraftAuthStep::RefreshOAuthToken, StatusCode::FORBIDDEN), None);
}
