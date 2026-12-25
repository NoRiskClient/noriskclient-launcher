use noriskclient_launcher_v3_lib::integrations::norisk_packs::LoaderStrategy;
use serde_json::Value;

#[test]
fn loader_strategy_keeps_its_config_spelling() {
    for spelling in ["exact", "latest_compatible", "min_compatible"] {
        let parsed: LoaderStrategy = serde_json::from_str(&format!("\"{spelling}\""))
            .unwrap_or_else(|e| panic!("pack configs still say {spelling}: {e}"));
        assert_eq!(
            serde_json::to_value(&parsed).unwrap(),
            Value::String(spelling.to_string())
        );
    }
}

#[test]
fn pack_jvm_rules_come_after_the_rules_of_their_parents() {
    let config: noriskclient_launcher_v3_lib::integrations::norisk_packs::NoriskModpacksConfig =
        serde_json::from_value(serde_json::json!({
            "packs": {
                "base": { "displayName": "Base", "description": "", "jvm": [{ "id": "base", "args": ["-XX:+UseStringDeduplication"] }] },
                "plain": { "displayName": "Plain", "description": "" },
                "child": {
                    "displayName": "Child",
                    "description": "",
                    "inheritsFrom": ["base", "plain"],
                    "jvm": [{ "id": "child", "args": ["-XX:+UseZGC"] }]
                }
            }
        }))
        .unwrap();

    let ids = |pack: &str| -> Vec<String> {
        config
            .get_resolved_pack_definition(pack)
            .unwrap()
            .jvm
            .map(|rules| rules.as_array().unwrap().iter().map(|rule| rule["id"].as_str().unwrap().to_string()).collect())
            .unwrap_or_default()
    };

    assert_eq!(ids("child"), vec!["base", "child"]);
    assert_eq!(ids("base"), vec!["base"]);
    assert!(ids("plain").is_empty());
}

#[test]
fn a_pack_adds_its_loader_versions_to_those_of_its_parent() {
    let config: noriskclient_launcher_v3_lib::integrations::norisk_packs::NoriskModpacksConfig =
        serde_json::from_value(serde_json::json!({
            "packs": {
                "base": {
                    "displayName": "Base",
                    "description": "",
                    "loaderPolicy": { "default": { "fabric": { "version": "0.17.0" }, "forge": { "version": "47.4.0" } } }
                },
                "child": {
                    "displayName": "Child",
                    "description": "",
                    "inheritsFrom": ["base"],
                    "loaderPolicy": { "default": { "fabric": { "version": "0.18.0" } } }
                },
                "plain": { "displayName": "Plain", "description": "" }
            }
        }))
        .unwrap();

    let policy = config.loader_policy("child").unwrap().unwrap();
    assert_eq!(policy.default["fabric"].version.as_deref(), Some("0.18.0"));
    assert_eq!(policy.default["forge"].version.as_deref(), Some("47.4.0"));
    assert!(config.loader_policy("plain").unwrap().is_none());
    assert!(config.loader_policy("missing").is_err());
}

fn fabric_for(minecraft_version: &str) -> Option<String> {
    let policy: noriskclient_launcher_v3_lib::integrations::norisk_packs::LoaderPolicy =
        serde_json::from_value(serde_json::json!({
            "default": { "fabric": { "version": "default" } },
            "byMinecraft": {
                "1.21": { "fabric": { "version": "for 1.21" } },
                "1.21.1": { "fabric": { "version": "for 1.21.1" } },
                "26.*": { "fabric": { "version": "for 26" } },
                "26.3": { "forge": { "version": "only forge" } }
            }
        }))
        .unwrap();
    policy.version_for(minecraft_version, "fabric")
}

#[test]
fn the_closest_minecraft_version_decides_the_loader() {
    assert_eq!(fabric_for("1.21.1").as_deref(), Some("for 1.21.1"));
    assert_eq!(fabric_for("1.21.10").as_deref(), Some("for 1.21"));
    assert_eq!(fabric_for("1.21").as_deref(), Some("for 1.21"));
    assert_eq!(fabric_for("26.3-snapshot-7").as_deref(), Some("for 26"));
    assert_eq!(fabric_for("1.20.1").as_deref(), Some("default"));
}
