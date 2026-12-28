use noriskclient_launcher_v3_lib::minecraft::downloads::mc_client_download::save_version_json;
use noriskclient_launcher_v3_lib::minecraft::dto::piston_meta::PistonMeta;
use serde_json::{json, Value};
use std::fs;

const REALMS_PATH: &str = "com/mojang/realms/1.14.17/realms-1.14.17.jar";

fn version() -> PistonMeta {
    serde_json::from_value(json!({
        "id": "1.14.3",
        "type": "release",
        "mainClass": "net.minecraft.client.main.Main",
        "minimumLauncherVersion": 21,
        "assets": "1.14",
        "assetIndex": { "id": "1.14", "sha1": "ab", "size": 1, "totalSize": 1, "url": "https://example.com/1.14.json" },
        "downloads": { "client": { "sha1": "ab", "size": 1, "url": "https://example.com/client.jar" } },
        "libraries": [{
            "name": "com.mojang:realms:1.14.17",
            "downloads": { "artifact": { "path": REALMS_PATH, "sha1": "cd", "size": 1, "url": "https://example.com/realms.jar" } }
        }],
        "releaseTime": "2019-06-24T12:52:52+00:00",
        "time": "2019-06-24T12:52:52+00:00"
    }))
    .unwrap()
}

#[tokio::test]
async fn forge_finds_the_realms_library_in_the_json_beside_the_client_jar() {
    let versions = tempfile::tempdir().unwrap();
    fs::create_dir(versions.path().join("1.14.3")).unwrap();

    save_version_json(versions.path(), &version()).await.unwrap();

    let saved = fs::read(versions.path().join("1.14.3/1.14.3.json")).unwrap();
    let saved: Value = serde_json::from_slice(&saved).unwrap();
    assert_eq!(saved["libraries"][0]["name"], "com.mojang:realms:1.14.17");
    assert_eq!(saved["libraries"][0]["downloads"]["artifact"]["path"], REALMS_PATH);
}
