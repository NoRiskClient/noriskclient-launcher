use serde_json::Value;

const PROD: &str = "https://*.norisk.gg";
const STAGING: &str = "https://*.noriskclient.dev";

fn policy(config: &str) -> Value {
    serde_json::from_str::<Value>(config).unwrap()["app"]["security"]["csp"].take()
}

#[test]
fn whatever_may_come_from_production_may_come_from_staging() {
    for config in [include_str!("../../tauri.conf.json"), include_str!("../../tauri.linux.conf.json")] {
        for (directive, sources) in policy(config).as_object().unwrap() {
            let allows = |source: &str| sources.as_array().unwrap().iter().any(|entry| entry == source);
            assert!(!allows(PROD) || allows(STAGING), "{directive}");
        }
    }
}
