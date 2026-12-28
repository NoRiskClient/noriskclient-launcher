use noriskclient_launcher_v3_lib::minecraft::dto::piston_meta::PistonMeta;
use serde_json::json;

fn version(java: Option<serde_json::Value>) -> PistonMeta {
    let mut meta = json!({
        "id": "1.6.4",
        "type": "release",
        "mainClass": "net.minecraft.client.main.Main",
        "minecraftArguments": "--username ${auth_player_name} --gameDir ${game_directory}",
        "minimumLauncherVersion": 4,
        "assets": "legacy",
        "assetIndex": { "id": "legacy", "sha1": "770572e8", "size": 109634, "totalSize": 153475165, "url": "https://example.com/legacy.json" },
        "downloads": { "client": { "sha1": "1703704407", "size": 5819, "url": "https://example.com/client.jar" } },
        "libraries": [],
        "releaseTime": "2013-09-19T15:52:37+00:00",
        "time": "2013-09-19T15:52:37+00:00"
    });
    if let Some(java) = java {
        meta["javaVersion"] = java;
    }
    serde_json::from_value(meta).unwrap()
}

#[test]
fn old_versions_that_name_no_java_run_on_java_8() {
    let java = version(None).java_version;
    assert_eq!((java.component.as_str(), java.major_version), ("jre-legacy", 8));
}

#[test]
fn versions_that_name_a_java_keep_it() {
    let java = version(Some(json!({ "component": "java-runtime-delta", "majorVersion": 21 }))).java_version;
    assert_eq!((java.component.as_str(), java.major_version), ("java-runtime-delta", 21));
}
