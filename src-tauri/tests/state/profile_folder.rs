use crate::harness::temp_db_handle;
use noriskclient_launcher_v3_lib::config::CUSTOM_GAME_DIR_CACHE;
use noriskclient_launcher_v3_lib::state::profile_state::{Profile, ProfileManager};
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::OnceLock;

fn profiles_dir() -> PathBuf {
    static GAME_DIR: OnceLock<PathBuf> = OnceLock::new();
    let game_dir = GAME_DIR.get_or_init(|| {
        let dir = tempfile::tempdir().unwrap().into_path();
        *CUSTOM_GAME_DIR_CACHE.write().unwrap() = Some(Some(dir.clone()));
        dir
    });
    game_dir.join("profiles")
}

fn profile(name: &str, group: &str) -> Profile {
    serde_json::from_value(json!({
        "name": name,
        "path": name,
        "game_version": "1.21.11",
        "loader": "fabric",
        "group": group,
        "use_shared_minecraft_folder": true
    }))
    .unwrap()
}

async fn manager_with(profile: &Profile) -> ProfileManager {
    let manager = ProfileManager::new(profiles_dir().join("profiles.json"), temp_db_handle().await)
        .unwrap();
    manager.create_profile(profile.clone()).await.unwrap();
    manager
}

async fn patch(manager: &ProfileManager, profile: &Profile, patch: Value) -> Profile {
    manager
        .patch_profile(profile.id, serde_json::from_value(patch).unwrap())
        .await
        .unwrap()
}

fn add_world(folder: &str) {
    std::fs::create_dir_all(profiles_dir().join(folder).join("saves/World")).unwrap();
}

#[tokio::test]
async fn leaving_a_shared_group_remembers_where_the_worlds_are() {
    let profile = profile("leaves-group", "Leaving");
    let manager = manager_with(&profile).await;
    add_world("groups/leaving");

    let moved = patch(&manager, &profile, json!({ "group": "modpacks" })).await;

    assert_eq!(
        moved.previous_folder(),
        Some(profiles_dir().join("groups").join("leaving"))
    );
}

#[tokio::test]
async fn a_second_change_without_a_start_keeps_the_folder_with_the_worlds() {
    let profile = profile("moves-twice", "First");
    let manager = manager_with(&profile).await;
    add_world("groups/first");

    patch(&manager, &profile, json!({ "group": "Second" })).await;
    let moved = patch(&manager, &profile, json!({ "group": "modpacks" })).await;

    assert_eq!(
        moved.previous_folder(),
        Some(profiles_dir().join("groups").join("first"))
    );
}

#[tokio::test]
async fn a_change_that_keeps_the_folder_remembers_nothing() {
    let profile = profile("stays-put", "server");
    let manager = manager_with(&profile).await;
    add_world("stays-put");

    let moved = patch(&manager, &profile, json!({ "group": "modpacks" })).await;

    assert_eq!(moved.previous_folder(), None);
}

#[test]
fn a_previous_folder_outside_the_profiles_is_ignored() {
    for folder in ["../../secrets", "/etc", ""] {
        let mut profile = profile("untrusted", "modpacks");
        profile
            .extra
            .insert("previous_folder".to_string(), json!(folder));
        assert_eq!(profile.previous_folder(), None, "{folder}");
    }
}
