use chrono::Utc;
use noriskclient_launcher_v3_lib::minecraft::api::norisk_api::ReviewLogin;
use noriskclient_launcher_v3_lib::minecraft::auth::minecraft_auth::*;
use noriskclient_launcher_v3_lib::minecraft::{window_arguments, GameArguments};
use noriskclient_launcher_v3_lib::state::profile_state::WindowSize;
use std::path::PathBuf;
use uuid::Uuid;

fn arguments_of(credentials: Option<Credentials>) -> GameArguments {
    GameArguments::new(
        credentials,
        "1.5.2".to_string(),
        PathBuf::from("/game"),
        "release".to_string(),
        "pre-1.6".to_string(),
        PathBuf::from("/assets"),
    )
}

#[test]
fn old_versions_get_the_session_of_the_account() {
    let mut account = review_credentials(
        ReviewLogin { value: String::new(), uuid: Uuid::from_u128(7), username: "Steve".to_string() },
        "",
        false,
        Utc::now(),
    );
    account.access_token = "secret".to_string();
    assert_eq!(
        arguments_of(Some(account)).replace_variables("${auth_session}"),
        "token:secret:00000000000000000000000000000007"
    );
}

#[test]
fn old_versions_get_a_dash_as_session_without_an_account() {
    assert_eq!(arguments_of(None).replace_variables("${auth_session}"), "-");
}

#[test]
fn the_fullscreen_switch_reaches_the_game() {
    let size = WindowSize { width: 1280, height: 720 };
    assert_eq!(window_arguments(None, true), ["--fullscreen"]);
    assert_eq!(
        window_arguments(Some(&size), true),
        ["--width", "1280", "--height", "720", "--fullscreen"]
    );
}

#[test]
fn a_profile_without_fullscreen_keeps_the_setting_of_the_game() {
    let size = WindowSize { width: 1280, height: 720 };
    assert!(window_arguments(None, false).is_empty());
    assert_eq!(window_arguments(Some(&size), false), ["--width", "1280", "--height", "720"]);
}
