use noriskclient_launcher_v3_lib::state::content_cache_state::ContentCacheManager;
use noriskclient_launcher_v3_lib::utils::player_names::{resolve_player_names, PlayerNameLookup};
use std::collections::HashMap;
use std::sync::Mutex;
use uuid::Uuid;

struct FakeLookup {
    known: HashMap<Uuid, String>,
    asked: Mutex<Vec<Uuid>>,
    offline: bool,
}

impl FakeLookup {
    fn knowing(names: &[(Uuid, &str)]) -> Self {
        Self {
            known: names
                .iter()
                .map(|(uuid, name)| (*uuid, name.to_string()))
                .collect(),
            asked: Mutex::new(Vec::new()),
            offline: false,
        }
    }

    fn offline() -> Self {
        Self {
            known: HashMap::new(),
            asked: Mutex::new(Vec::new()),
            offline: true,
        }
    }

    fn asked(&self) -> Vec<Uuid> {
        self.asked.lock().unwrap().clone()
    }
}

impl PlayerNameLookup for FakeLookup {
    async fn lookup(&self, uuids: &[Uuid]) -> Option<Vec<(Uuid, String)>> {
        self.asked.lock().unwrap().extend_from_slice(uuids);
        if self.offline {
            return None;
        }
        Some(
            uuids
                .iter()
                .filter_map(|uuid| self.known.get(uuid).map(|name| (*uuid, name.clone())))
                .collect(),
        )
    }
}

async fn cache() -> ContentCacheManager {
    ContentCacheManager::new(crate::harness::temp_db_handle().await).unwrap()
}

#[tokio::test]
async fn a_name_is_looked_up_once_and_then_read_from_the_database() {
    let cache = cache().await;
    let steve = Uuid::new_v4();
    let lookup = FakeLookup::knowing(&[(steve, "Steve")]);

    let first = resolve_player_names(&cache, &[steve], &lookup).await;
    let second = resolve_player_names(&cache, &[steve], &lookup).await;

    assert_eq!(first.get(&steve).map(String::as_str), Some("Steve"));
    assert_eq!(second.get(&steve).map(String::as_str), Some("Steve"));
    assert_eq!(lookup.asked(), vec![steve]);
}

#[tokio::test]
async fn only_players_without_a_known_name_are_looked_up() {
    let cache = cache().await;
    let steve = Uuid::new_v4();
    let alex = Uuid::new_v4();
    let lookup = FakeLookup::knowing(&[(steve, "Steve"), (alex, "Alex")]);

    resolve_player_names(&cache, &[steve], &lookup).await;
    let names = resolve_player_names(&cache, &[steve, alex], &lookup).await;

    assert_eq!(names.len(), 2);
    assert_eq!(lookup.asked(), vec![steve, alex]);
}

#[tokio::test]
async fn a_player_nobody_knows_stays_without_a_name() {
    let cache = cache().await;
    let ghost = Uuid::new_v4();

    let names = resolve_player_names(&cache, &[ghost], &FakeLookup::knowing(&[])).await;

    assert!(names.get(&ghost).is_none());
}

#[tokio::test]
async fn an_outdated_name_is_still_shown_when_the_lookup_is_unreachable() {
    let cache = cache().await;
    let steve = Uuid::new_v4();
    cache.put_player_name(&steve, "OldSteve", 0).await;

    let names = resolve_player_names(&cache, &[steve], &FakeLookup::offline()).await;

    assert_eq!(names.get(&steve).map(String::as_str), Some("OldSteve"));
}

#[tokio::test]
async fn an_outdated_name_is_refreshed_when_the_lookup_answers() {
    let cache = cache().await;
    let steve = Uuid::new_v4();
    cache.put_player_name(&steve, "OldSteve", 0).await;

    let names = resolve_player_names(
        &cache,
        &[steve],
        &FakeLookup::knowing(&[(steve, "NewSteve")]),
    )
    .await;

    assert_eq!(names.get(&steve).map(String::as_str), Some("NewSteve"));
}
