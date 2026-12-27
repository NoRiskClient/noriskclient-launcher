use chrono::{Duration, Utc};
use jsonwebtoken::{encode, EncodingKey, Header};
use noriskclient_launcher_v3_lib::minecraft::api::norisk_api::{review_login_error, ReviewLogin};
use noriskclient_launcher_v3_lib::minecraft::auth::minecraft_auth::*;
use uuid::Uuid;

fn jwt(username: &str, exp: i64) -> String {
    encode(
        &Header::default(),
        &serde_json::json!({ "exp": exp, "username": username }),
        &EncodingKey::from_secret(b"test"),
    )
    .unwrap()
}

fn review_account(token: String) -> Credentials {
    review_credentials(
        ReviewLogin { value: token, uuid: Uuid::new_v4(), username: "Reviewer".to_string() },
        "secret-code",
        false,
        Utc::now(),
    )
}

#[test]
fn review_account_never_needs_a_microsoft_refresh() {
    let account = review_account(jwt("Reviewer", (Utc::now() + Duration::hours(24)).timestamp()));
    assert!(account.is_review());
    assert!(account.mc_access_token_expires.is_none());
    assert!(!mc_token_stale(&account, false));
}

#[test]
fn microsoft_account_without_mc_expiry_still_refreshes() {
    let mut account = review_account(jwt("Reviewer", 0));
    account.auth_flow = Some(AuthFlow::Sisu);
    assert!(mc_token_stale(&account, false));
}

#[test]
fn running_game_keeps_its_token_until_it_expires() {
    let mut account = review_account(jwt("Player", 0));
    account.auth_flow = Some(AuthFlow::Sisu);

    account.mc_access_token_expires = Some(Utc::now() + Duration::hours(3));
    assert!(mc_token_stale(&account, false));
    assert!(!mc_token_stale(&account, true));

    account.mc_access_token_expires = Some(Utc::now() - Duration::minutes(1));
    assert!(mc_token_stale(&account, true));
}

#[test]
fn expired_norisk_token_needs_refresh() {
    let account = review_account(jwt("Reviewer", (Utc::now() - Duration::hours(1)).timestamp()));
    assert!(MinecraftAuthStore::norisk_token_needs_refresh(&account, false));
}

#[test]
fn valid_norisk_token_does_not_need_refresh() {
    let account = review_account(jwt("Reviewer", (Utc::now() + Duration::hours(24)).timestamp()));
    assert!(!MinecraftAuthStore::norisk_token_needs_refresh(&account, false));
}

#[test]
fn token_for_other_mode_is_missing_and_needs_refresh() {
    let account = review_account(jwt("Reviewer", (Utc::now() + Duration::hours(24)).timestamp()));
    assert!(MinecraftAuthStore::norisk_token_needs_refresh(&account, true));
}

#[test]
fn review_account_keeps_its_code_across_save_and_load() {
    let account = review_account(jwt("Reviewer", 0));
    let loaded: Credentials = serde_json::from_str(&serde_json::to_string(&account).unwrap()).unwrap();
    assert!(loaded.is_review());
    assert_eq!(loaded.review_code.as_deref(), Some("secret-code"));
    assert!(loaded.active);
}

#[test]
fn old_accounts_json_without_new_fields_still_loads() {
    let json = r#"[{
        "id": "069a79f4-44e9-4726-a5be-fca90e38aaf5",
        "username": "Notch",
        "access_token": "mc",
        "refresh_token": "ms",
        "expires": "2026-01-01T00:00:00Z",
        "norisk_credentials": { "production": null, "experimental": null },
        "active": true
    }]"#;
    let accounts: Vec<Credentials> = serde_json::from_str(json).unwrap();
    assert!(!accounts[0].is_review());
    assert!(accounts[0].review_code.is_none());
    assert!(accounts[0].auth_flow.is_none());
}

#[test]
fn review_errors_tell_the_user_what_went_wrong() {
    assert!(review_login_error(401).to_string().contains("Wrong review code"));
    assert!(review_login_error(404).to_string().contains("not available"));
    assert!(review_login_error(429).to_string().contains("Too many tries"));
}

fn experimental_account(domain: Option<&str>) -> Credentials {
    let mut account = review_account(jwt("Reviewer", 0));
    account.norisk_credentials.experimental = Some(NoRiskToken {
        value: jwt("Reviewer", (Utc::now() + Duration::hours(24)).timestamp()),
        domain: domain.map(str::to_string),
    });
    account
}

#[test]
fn a_token_is_only_handed_out_for_the_backend_that_issued_it() {
    let staging = experimental_account(Some("noriskclient.dev"));
    assert!(staging.norisk_credentials.get_token_for_mode(true).is_ok());
    assert!(!MinecraftAuthStore::norisk_token_needs_refresh(&staging, true));

    let dev = experimental_account(Some("feature.developer.noriskclient.dev"));
    assert!(dev.norisk_credentials.get_token_for_mode(true).is_err());
    assert!(MinecraftAuthStore::norisk_token_needs_refresh(&dev, true));
}

#[test]
fn a_staging_token_saved_before_domains_existed_is_renewed_but_not_lost() {
    let account = experimental_account(None);
    assert!(MinecraftAuthStore::norisk_token_needs_refresh(&account, true));
    assert!(account.norisk_credentials.get_token_for_mode(true).is_ok());
    assert!(!account.norisk_credentials.experimental.unwrap().issued_by("feature.developer.noriskclient.dev"));
}

#[test]
fn a_production_token_saved_before_domains_existed_still_works() {
    let mut account = review_account(jwt("Reviewer", (Utc::now() + Duration::hours(24)).timestamp()));
    account.norisk_credentials.production.as_mut().unwrap().domain = None;
    assert!(account.norisk_credentials.get_token_for_mode(false).is_ok());
    assert!(!MinecraftAuthStore::norisk_token_needs_refresh(&account, false));
}

#[test]
fn the_active_account_decides_whether_staging_is_needed() {
    let mut review = review_account(jwt("Reviewer", 0));
    let mut player = review_account(jwt("Player", 0));
    player.auth_flow = Some(AuthFlow::Sisu);
    player.active = false;
    assert!(active_needs_staging(&[player.clone(), review.clone()]));

    review.active = false;
    player.active = true;
    assert!(!active_needs_staging(&[player.clone(), review]));
    assert!(!active_needs_staging(&[player]));
    assert!(!active_needs_staging(&[]));
}
