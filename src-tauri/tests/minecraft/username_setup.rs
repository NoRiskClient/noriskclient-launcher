use noriskclient_launcher_v3_lib::minecraft::api::norisk_api::ReviewLogin;
use noriskclient_launcher_v3_lib::minecraft::auth::minecraft_auth::*;
use chrono::Utc;
use reqwest::StatusCode;
use uuid::Uuid;

fn account(username: &str, access_token: &str) -> Credentials {
    let mut account = review_credentials(
        ReviewLogin { value: String::new(), uuid: Uuid::nil(), username: username.to_string() },
        "",
        false,
        Utc::now(),
    );
    account.access_token = access_token.to_string();
    account
}

#[test]
fn account_without_a_name_is_told_apart_from_a_broken_response() {
    let body = r#"{ "path" : "/minecraft/profile", "error" : "NOT_FOUND", "errorMessage" : "Not Found" }"#;
    assert!(matches!(
        parse_profile_response(StatusCode::NOT_FOUND, body.to_string()),
        Err(MinecraftAuthenticationError::NoMinecraftProfile)
    ));
    assert!(matches!(
        parse_profile_response(StatusCode::SERVICE_UNAVAILABLE, "<html>".to_string()),
        Err(MinecraftAuthenticationError::DeserializeResponse { .. })
    ));
}

#[test]
fn existing_profile_is_read() {
    let body = r#"{ "id": "069a79f444e94726a5befca90e38aaf5", "name": "Notch", "skins": [], "capes": [] }"#;
    let profile = parse_profile_response(StatusCode::OK, body.to_string()).unwrap();
    assert_eq!(profile.name, "Notch");
}

#[test]
fn profile_without_an_id_is_rejected() {
    let body = r#"{ "name": "Notch" }"#;
    assert!(parse_profile_response(StatusCode::OK, body.to_string()).is_err());
}

#[test]
fn availability_answers_are_understood() {
    for (answer, expected) in [
        ("AVAILABLE", UsernameAvailability::Available),
        ("DUPLICATE", UsernameAvailability::Duplicate),
        ("NOT_ALLOWED", UsernameAvailability::NotAllowed),
    ] {
        let body = format!(r#"{{ "status": "{answer}" }}"#);
        assert_eq!(parse_availability_response(StatusCode::OK, body).unwrap(), expected);
    }
    assert!(parse_availability_response(StatusCode::TOO_MANY_REQUESTS, "{}".to_string()).is_err());
}

#[test]
fn only_minecraft_names_are_accepted() {
    for name in ["abc", "Player_01", "sixteen_letters_"] {
        assert!(is_valid_username(name), "{name}");
    }
    for name in ["ab", "seventeen_letters", "with space", "../profile", "Jürgen"] {
        assert!(!is_valid_username(name), "{name}");
    }
}

#[test]
fn token_refresh_started_before_a_rename_keeps_the_new_name() {
    let mut stored = account("OldName", "old-token");
    let refreshed = account("OldName", "new-token");
    stored.username = "NewName".to_string();
    stored.apply_refresh(refreshed);
    assert_eq!(stored.username, "NewName");
    assert_eq!(stored.access_token, "new-token");
}

#[test]
fn token_refresh_started_before_an_account_switch_keeps_the_chosen_account() {
    for active in [false, true] {
        let mut stored = account("Player", "old-token");
        let mut refreshed = account("Player", "new-token");
        stored.active = active;
        refreshed.active = !active;
        stored.apply_refresh(refreshed);
        assert_eq!(stored.active, active);
        assert_eq!(stored.access_token, "new-token");
    }
}
