use noriskclient_launcher_v3_lib::integrations::curseforge::*;
use noriskclient_launcher_v3_lib::state::profile_state::ModLoader;
use serde_json::json;

#[test]
fn extracts_plain_loader_versions() {
    assert_eq!(
        extract_loader_version("forge-50.0.0", Some("1.21.1")).as_deref(),
        Some("50.0.0")
    );
    assert_eq!(
        extract_loader_version("fabric-0.15.11", Some("1.21.1")).as_deref(),
        Some("0.15.11")
    );
    assert_eq!(
        extract_loader_version("quilt-0.17.0", Some("1.20.1")).as_deref(),
        Some("0.17.0")
    );
    assert_eq!(
        extract_loader_version("neoforge-21.1.203", Some("1.21.1")).as_deref(),
        Some("21.1.203")
    );
}

#[test]
fn strips_the_neoforge_1_20_1_prefix() {
    assert_eq!(
        extract_loader_version("neoforge-1.20.1-47.1.106", Some("1.20.1")).as_deref(),
        Some("47.1.106")
    );
    assert_eq!(
        extract_loader_version("neoforge-1.20.1", Some("1.20.1")).as_deref(),
        Some("1.20.1")
    );
    assert_eq!(
        extract_loader_version("neoforge-1.20.1-47.1.106", None).as_deref(),
        Some("1.20.1-47.1.106")
    );
}

#[test]
fn tolerates_the_fabric_loader_spelling() {
    assert_eq!(
        extract_loader_version("fabric-loader-0.15.11", Some("1.21.1")).as_deref(),
        Some("0.15.11")
    );
}

#[test]
fn rejects_ids_without_a_known_loader() {
    assert_eq!(
        extract_loader_version("liteloader-1.12", Some("1.12")),
        None
    );
    assert_eq!(extract_loader_version("forge", Some("1.21.1")), None);
    assert_eq!(extract_loader_version("", Some("1.21.1")), None);
}

#[test]
fn primary_loader_wins_over_first_entry() {
    let loaders = vec![
        CurseForgeModLoader {
            id: "fabric-0.15.11".to_string(),
            primary: Some(false),
        },
        CurseForgeModLoader {
            id: "neoforge-1.20.1-47.1.106".to_string(),
            primary: Some(true),
        },
    ];

    let (loader, version) = determine_loader_from_curseforge_loaders(&loaders, Some("1.20.1"));
    assert_eq!(loader, ModLoader::NeoForge);
    assert_eq!(version.as_deref(), Some("47.1.106"));
}

fn update_offered_for(installed_file: u32, loader: &str) -> Option<u32> {
    let file = |id: u32| {
        json!({
            "id": id, "gameId": 432, "modId": 394468, "isAvailable": true, "displayName": "Sodium",
            "fileName": "sodium.jar", "releaseType": 1, "fileStatus": 4, "hashes": [],
            "fileDate": "2025-10-10T00:00:00Z", "fileLength": 1, "downloadCount": 1,
            "downloadUrl": "https://example.com/sodium.jar", "gameVersions": ["1.21.8"],
            "dependencies": [], "alternateFileId": 0, "isServerPack": false,
            "fileFingerprint": 1, "modules": []
        })
    };
    let index = |id: u32, mod_loader: u32| {
        json!({"gameVersion": "1.21.8", "fileId": id, "filename": "sodium.jar", "releaseType": 1, "modLoader": mod_loader})
    };
    let sodium: CurseForgeMod = serde_json::from_value(json!({
        "id": 394468, "gameId": 432, "name": "Sodium", "slug": "sodium", "summary": "", "status": 4,
        "links": {"websiteUrl": ""}, "downloadCount": 1, "isFeatured": false, "primaryCategoryId": 1,
        "mainFileId": 20, "dateCreated": "", "dateModified": "", "dateReleased": "",
        "gamePopularityRank": 1, "isAvailable": true, "thumbsUpCount": 0,
        "latestFilesIndexes": [index(26, 6), index(25, 5), index(24, 4), index(21, 1)]
    }))
    .unwrap();
    let installed: CurseForgeFingerprintMatch =
        serde_json::from_value(json!({"id": 394468, "file": file(installed_file)})).unwrap();

    check_mod_update_by_file_index(&sodium, &installed, &["1.21.8".to_string()], &[loader.to_string()])
        .map(|update| update.file_id)
}

#[test]
fn offers_the_update_built_for_the_installed_loader() {
    assert_eq!(update_offered_for(10, "forge"), Some(21));
    assert_eq!(update_offered_for(10, "fabric"), Some(24));
    assert_eq!(update_offered_for(10, "quilt"), Some(25));
    assert_eq!(update_offered_for(10, "neoforge"), Some(26));
}

#[test]
fn replaces_a_file_built_for_another_loader_even_with_an_older_one() {
    assert_eq!(update_offered_for(26, "fabric"), Some(24));
    assert_eq!(update_offered_for(24, "forge"), Some(21));
}

#[test]
fn offers_no_older_file_when_the_installed_one_fits_the_loader() {
    assert_eq!(update_offered_for(24, "fabric"), None);
    assert_eq!(update_offered_for(21, "forge"), None);
}

#[test]
fn asks_for_every_page_of_files_the_api_can_reach() {
    let starts = |total| following_page_starts(total).collect::<Vec<_>>();
    assert!(starts(0).is_empty());
    assert!(starts(50).is_empty());
    assert_eq!(starts(51), [50]);
    assert_eq!(starts(151), [50, 100, 150]);
    assert_eq!(starts(12_000).last(), Some(&9_950));
}
