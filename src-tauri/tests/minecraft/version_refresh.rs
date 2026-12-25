use noriskclient_launcher_v3_lib::minecraft::api::version_refresh::{claim_refresh, REFRESH_EVERY};
use std::path::Path;
use std::time::{Duration, Instant};

#[test]
fn many_cards_ask_the_internet_only_once() {
    let cache = Path::new("fabric_versions_many_cards.json");
    let now = Instant::now();
    let refreshes = (0..12).filter(|_| claim_refresh(cache, now)).count();
    assert_eq!(refreshes, 1);
}

#[test]
fn versions_are_refreshed_again_later() {
    let cache = Path::new("fabric_versions_later.json");
    let now = Instant::now();
    assert!(claim_refresh(cache, now));
    assert!(!claim_refresh(cache, now + REFRESH_EVERY - Duration::from_secs(1)));
    assert!(claim_refresh(cache, now + REFRESH_EVERY));
}

#[test]
fn every_version_list_is_refreshed_on_its_own() {
    let now = Instant::now();
    assert!(claim_refresh(Path::new("fabric_versions_own_a.json"), now));
    assert!(claim_refresh(Path::new("fabric_versions_own_b.json"), now));
}
