use noriskclient_launcher_v3_lib::utils::flathub::{is_stable_branch, newer_release};
use semver::Version;
use serde_json::json;

fn offered(listed: &str, installed: &str) -> Option<String> {
    let listing = serde_json::from_value(json!({ "releases": [{ "version": listed }, { "version": "0.1.0" }] })).unwrap();
    newer_release(&listing, &Version::parse(installed).unwrap()).map(|update| update.version)
}

#[test]
fn only_a_version_newer_than_the_installed_one_is_offered() {
    assert_eq!(offered("0.6.33", "0.6.32"), Some("0.6.33".to_string()));
    assert_eq!(offered("0.6.31", "0.6.31"), None);
    assert_eq!(offered("0.6.31", "0.6.32"), None);
}

#[test]
fn flathub_beta_versions_count_as_older_than_their_release() {
    assert_eq!(offered("0.6.33~beta.5", "0.6.33"), None);
    assert_eq!(offered("0.6.33~beta.5", "0.6.33-beta.4"), Some("0.6.33-beta.5".to_string()));
}

#[test]
fn only_installs_from_the_stable_branch_are_compared_with_flathub() {
    assert!(is_stable_branch("[Instance]\ninstance-id=1\nbranch=stable\narch=x86_64\n"));
    assert!(!is_stable_branch("[Instance]\nbranch=beta\n"));
    assert!(!is_stable_branch(""));
}
