use noriskclient_launcher_v3_lib::minecraft::dto::piston_meta::PistonMeta;
use noriskclient_launcher_v3_lib::minecraft::launch::quick_play::quick_play_arguments;
use serde_json::{json, Value};

fn version(id: &str, release_time: &str, arguments: Value) -> PistonMeta {
    let file = json!({ "id": id, "sha1": "", "size": 0, "totalSize": 0, "url": "" });
    serde_json::from_value(json!({
        "id": id,
        "type": "release",
        "releaseTime": release_time,
        "time": release_time,
        "mainClass": "net.minecraft.client.main.Main",
        "libraries": [],
        "assets": id,
        "assetIndex": file,
        "downloads": { "client": file },
        "complianceLevel": 0,
        "minimumLauncherVersion": 18,
        "javaVersion": { "component": "jre-legacy", "majorVersion": 8 },
        "arguments": arguments
    }))
    .unwrap()
}

fn optional_arguments(features: &[&str]) -> Value {
    let game: Vec<Value> = features
        .iter()
        .map(|feature| json!({ "rules": [{ "action": "allow", "features": { *feature: true } }], "value": "--unused" }))
        .collect();
    json!({ "game": game, "jvm": [] })
}

fn minecraft_1_8_9() -> PistonMeta {
    version("1.8.9", "2015-12-03T09:24:39+00:00", Value::Null)
}

fn minecraft_1_19_1() -> PistonMeta {
    version("1.19.1", "2022-07-27T09:25:33+00:00", optional_arguments(&["is_demo_user"]))
}

fn minecraft_1_20() -> PistonMeta {
    let arguments = optional_arguments(&["is_demo_user", "has_quick_plays_support"]);
    version("1.20", "2023-06-02T08:36:17+00:00", arguments)
}

#[tokio::test]
async fn minecraft_1_20_joins_with_quick_play() {
    let version = minecraft_1_20();
    let server = quick_play_arguments(&version, None, Some("example.com:25566"), &[]).await;
    assert_eq!(server, ["--quickPlayMultiplayer", "example.com:25566"]);
    let world = quick_play_arguments(&version, Some("My World"), None, &[]).await;
    assert_eq!(world, ["--quickPlaySingleplayer", "My World"]);
}

#[tokio::test]
async fn older_versions_join_with_server_and_port() {
    for version in [minecraft_1_8_9(), minecraft_1_19_1()] {
        for (address, host, port) in [
            ("example.com:25566", "example.com", "25566"),
            ("127.0.0.1", "127.0.0.1", "25565"),
            ("[::1]:25570", "::1", "25570"),
        ] {
            let joined = quick_play_arguments(&version, None, Some(address), &[]).await;
            assert_eq!(joined, ["--server", host, "--port", port]);
        }
    }
}

#[tokio::test]
async fn versions_that_connect_before_resources_are_loaded_do_not_join() {
    for (id, release_time) in [
        ("1.14", "2019-04-23T14:52:44+00:00"),
        ("1.16.5", "2021-01-14T16:05:32+00:00"),
        ("1.19", "2022-06-07T09:42:18+00:00"),
    ] {
        let version = version(id, release_time, optional_arguments(&["is_demo_user"]));
        assert!(quick_play_arguments(&version, None, Some("example.com:25566"), &[]).await.is_empty());
    }
}

#[tokio::test]
async fn older_versions_start_normally_when_joining_is_impossible() {
    let version = minecraft_1_8_9();
    let own = ["--server".to_string(), "example.org".to_string()];
    assert!(quick_play_arguments(&version, Some("My World"), None, &[]).await.is_empty());
    assert!(quick_play_arguments(&version, None, Some("example.com:port"), &[]).await.is_empty());
    assert!(quick_play_arguments(&version, None, Some("example.com:25566"), &own).await.is_empty());
}
