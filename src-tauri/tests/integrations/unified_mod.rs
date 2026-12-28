use noriskclient_launcher_v3_lib::integrations::unified_mod::*;
use serde_json::json;
use std::collections::HashMap;

#[test]
fn finds_files_whose_fingerprint_was_replaced_by_the_project_id() {
    let request: UnifiedUpdateCheckRequest = serde_json::from_value(json!({
        "hashes": ["419699", "3528719163"], "algorithm": "sha1",
        "loaders": ["neoforge"], "game_versions": ["1.21.1"],
        "hash_fingerprints": {"419699": 419699, "3528719163": 3528719163u64},
        "hash_installed_info": {
            "419699": {"project_id": 419699, "file_id": 9608862},
            "3528719163": {"project_id": 283644, "file_id": 9153039}
        }
    }))
    .unwrap();

    assert_eq!(
        request.files_with_lost_fingerprint(),
        HashMap::from([(9608862, "419699".to_string())])
    );
}
