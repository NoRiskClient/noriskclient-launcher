use noriskclient_launcher_v3_lib::minecraft::api::quilt_api::{latest_stable, parse_versions_newest_first};
use noriskclient_launcher_v3_lib::minecraft::dto::quilt_meta::QuiltVersionInfo;
use serde_json::{json, Value};

fn entry(version: &str, intermediary: Option<&str>) -> Value {
    let mut entry = json!({
        "loader": {
            "maven": format!("org.quiltmc:quilt-loader:{version}"),
            "version": version,
            "build": 9,
            "separator": "."
        },
        "launcherMeta": {
            "version": 2,
            "min_java_version": 8,
            "libraries": { "client": [], "common": [], "server": [] },
            "mainClass": { "client": "KnotClient", "server": "KnotServer" }
        }
    });
    if let Some(minecraft) = intermediary {
        entry["intermediary"] = json!({
            "maven": format!("net.fabricmc:intermediary:{minecraft}"),
            "version": minecraft
        });
    }
    entry
}

fn parse(entries: Vec<Value>) -> Vec<QuiltVersionInfo> {
    parse_versions_newest_first(&Value::from(entries).to_string()).unwrap()
}

#[test]
fn versions_without_intermediary_are_accepted() {
    let versions = parse(vec![entry("0.30.2", None)]);
    assert_eq!(versions[0].loader.version, "0.30.2");
    assert!(versions[0].intermediary.is_none());
}

#[test]
fn intermediary_of_older_minecraft_versions_is_kept() {
    let versions = parse(vec![entry("0.30.2", Some("1.21.11"))]);
    let intermediary = versions[0].intermediary.as_ref().unwrap();
    assert_eq!(intermediary.maven, "net.fabricmc:intermediary:1.21.11");
}

#[test]
fn newest_loader_comes_first() {
    let versions = parse(vec![
        entry("0.20.0-beta.9", None),
        entry("0.31.0-beta.9", None),
        entry("0.30.2", None),
        entry("0.31.0-beta.10", None),
        entry("0.30.2-beta.1", None),
    ]);
    let order: Vec<_> = versions.iter().map(|v| v.loader.version.as_str()).collect();
    assert_eq!(
        order,
        ["0.31.0-beta.10", "0.31.0-beta.9", "0.30.2", "0.30.2-beta.1", "0.20.0-beta.9"]
    );
}

#[test]
fn versions_survive_the_cache() {
    let versions = parse(vec![entry("0.30.2", None), entry("0.30.1", Some("1.21.11"))]);
    let cached = serde_json::to_string(&versions).unwrap();
    let restored = parse_versions_newest_first(&cached).unwrap();
    assert!(restored[0].intermediary.is_none());
    assert!(restored[1].intermediary.is_some());
}

#[test]
fn releases_are_stable_and_previews_are_not() {
    let versions = parse(vec![
        entry("0.31.0-beta.9", None),
        entry("0.30.2", None),
        entry("0.18.4-pre.3", None),
    ]);
    let stable: Vec<_> = versions.iter().map(|v| v.loader.stable).collect();
    assert_eq!(stable, [false, true, false]);
}

#[test]
fn latest_stable_is_the_newest_release() {
    let mut old_release_with_high_build = entry("0.17.11", None);
    old_release_with_high_build["loader"]["build"] = json!(11);
    let mut newest_release = entry("0.30.2", None);
    newest_release["loader"]["build"] = json!(2);
    let versions = parse(vec![
        old_release_with_high_build,
        entry("0.31.0-beta.9", None),
        newest_release,
    ]);
    assert_eq!(latest_stable(versions).unwrap().loader.version, "0.30.2");
}

#[test]
fn previews_alone_have_no_latest_stable() {
    assert!(latest_stable(parse(vec![entry("0.31.0-beta.9", None)])).is_none());
}
