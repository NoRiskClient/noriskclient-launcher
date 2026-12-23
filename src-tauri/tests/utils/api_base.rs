use noriskclient_launcher_v3_lib::utils::api_base::{
    baked_override, hosted_domain, is_conventional_dev_server, normalize_dev_server,
    resolve_api_base, resolve_api_url, resolve_ws_base, service_env_var, service_of,
};

const LOCAL: &str = "http://127.0.0.1:47180/api/v1";
const LOCAL_SERVICE: &str = "http://127.0.0.1:8083/api/v1";

#[test]
fn without_an_override_production_and_staging_stay_as_before() {
    assert_eq!(resolve_api_base(false, None), "https://api.norisk.gg/api/v1");
    assert_eq!(resolve_api_base(true, None), "https://api.noriskclient.dev/api/v1");
}

#[test]
fn without_any_override_launcher_mcreal_and_core_paths_stay_on_prod_and_staging() {
    assert_eq!(
        resolve_api_url(false, "launcher/auth/review", None, None),
        "https://api.norisk.gg/api/v1/launcher/auth/review"
    );
    assert_eq!(
        resolve_api_url(false, "mcreal/user/profile/x", None, None),
        "https://api.norisk.gg/api/v1/mcreal/user/profile/x"
    );
    assert_eq!(
        resolve_api_url(true, "/core/notifications", None, None),
        "https://api.noriskclient.dev/api/v1/core/notifications"
    );
}

#[test]
fn a_blank_override_is_ignored() {
    assert_eq!(resolve_api_base(false, Some("  ")), "https://api.norisk.gg/api/v1");
    assert_eq!(
        resolve_api_url(false, "core/users/online", Some(" "), Some("")),
        "https://api.norisk.gg/api/v1/core/users/online"
    );
}

#[test]
fn an_override_is_used_in_both_modes() {
    assert_eq!(resolve_api_base(false, Some(LOCAL)), LOCAL);
    assert_eq!(resolve_api_base(true, Some(LOCAL)), LOCAL);
}

#[test]
fn a_trailing_slash_on_the_override_is_dropped() {
    assert_eq!(resolve_api_base(true, Some("http://127.0.0.1:47180/api/v1/")), LOCAL);
    assert_eq!(
        resolve_api_url(false, "core", Some("http://127.0.0.1:47180/api/v1/"), None),
        "http://127.0.0.1:47180/api/v1/core"
    );
}

#[test]
fn the_global_override_is_the_fallback_for_every_service() {
    assert_eq!(
        resolve_api_url(false, "launcher/news", Some(LOCAL), None),
        "http://127.0.0.1:47180/api/v1/launcher/news"
    );
    assert_eq!(
        resolve_api_url(true, "payback/legal/updates", Some(LOCAL), None),
        "http://127.0.0.1:47180/api/v1/payback/legal/updates"
    );
}

#[test]
fn a_service_override_wins_over_the_global_override() {
    assert_eq!(
        resolve_api_url(false, "cosmetics/cape/browse/v2", Some(LOCAL), Some(LOCAL_SERVICE)),
        "http://127.0.0.1:8083/api/v1/cosmetics/cape/browse/v2"
    );
}

#[test]
fn a_service_override_alone_replaces_staging_for_that_service() {
    assert_eq!(
        resolve_api_url(true, "mcreal/feed", None, Some(LOCAL_SERVICE)),
        "http://127.0.0.1:8083/api/v1/mcreal/feed"
    );
}

#[test]
fn the_service_is_the_first_path_segment() {
    assert_eq!(service_of("launcher/auth/review"), "launcher");
    assert_eq!(service_of("/core/notifications"), "core");
    assert_eq!(service_of("payback/shares"), "payback");
    assert_eq!(service_of("mobile/ws?uuid=1"), "mobile");
    assert_eq!(service_of("support"), "support");
}

#[test]
fn the_service_env_var_uses_the_uppercase_first_segment() {
    assert_eq!(service_env_var("mcreal"), "NRC_API_BASE_MCREAL");
    assert_eq!(service_env_var("/launcher/auth/review"), "NRC_API_BASE_LAUNCHER");
    assert_eq!(service_env_var("payback/shares"), "NRC_API_BASE_PAYBACK");
}

#[test]
fn an_unknown_service_without_its_own_override_falls_back() {
    assert_eq!(
        resolve_api_url(false, "unknownservice/x", None, None),
        "https://api.norisk.gg/api/v1/unknownservice/x"
    );
    assert_eq!(
        resolve_api_url(false, "unknownservice/x", Some(LOCAL), None),
        "http://127.0.0.1:47180/api/v1/unknownservice/x"
    );
}

#[test]
fn the_websocket_base_follows_the_http_scheme() {
    assert_eq!(resolve_ws_base("https://api.noriskclient.dev/api/v1", None), "wss://api.noriskclient.dev/api/v1");
    assert_eq!(resolve_ws_base("http://127.0.0.1:47180/api/v1/", None), "ws://127.0.0.1:47180/api/v1");
}

#[test]
fn a_launcher_override_moves_the_launcher_websocket() {
    let http = resolve_api_url(true, "launcher/ws?uuid=1&broker=nats", None, Some(LOCAL));
    assert_eq!(resolve_ws_base(&http, None), "ws://127.0.0.1:47180/api/v1/launcher/ws?uuid=1&broker=nats");
}

#[test]
fn an_explicit_websocket_base_wins() {
    assert_eq!(resolve_ws_base(LOCAL, Some("ws://127.0.0.1:9000/api/v1/")), "ws://127.0.0.1:9000/api/v1");
}

#[test]
fn overrides_baked_into_a_mobile_build_are_found_by_name() {
    let spec = Some("NRC_API_BASE_LAUNCHER=http://10.0.2.2:47180/api/v1; NRC_WS_BASE = ws://10.0.2.2:47180/api/v1");
    assert_eq!(
        baked_override(spec, "NRC_API_BASE_LAUNCHER").as_deref(),
        Some("http://10.0.2.2:47180/api/v1")
    );
    assert_eq!(baked_override(spec, "NRC_WS_BASE").as_deref(), Some("ws://10.0.2.2:47180/api/v1"));
    assert_eq!(baked_override(spec, "NRC_API_BASE_MCREAL"), None);
    assert_eq!(baked_override(None, "NRC_API_BASE_LAUNCHER"), None);
    assert_eq!(baked_override(Some("NRC_API_BASE_LAUNCHER= "), "NRC_API_BASE_LAUNCHER"), None);
}

#[test]
fn a_dev_server_replaces_staging_only_in_experimental_mode() {
    let dev = Some("feature.developer.noriskclient.dev");
    assert_eq!(hosted_domain(true, dev), "feature.developer.noriskclient.dev");
    assert_eq!(hosted_domain(true, None), "noriskclient.dev");
    assert_eq!(hosted_domain(false, dev), "norisk.gg");
}

#[test]
fn any_host_is_accepted_as_dev_server() {
    assert_eq!(
        normalize_dev_server(" https://Feature.developer.noriskclient.dev/ ").as_deref(),
        Some("feature.developer.noriskclient.dev")
    );
    assert_eq!(normalize_dev_server("dev.example.com").as_deref(), Some("dev.example.com"));
    assert_eq!(normalize_dev_server("localhost:8080").as_deref(), Some("localhost:8080"));
    assert_eq!(normalize_dev_server("feature..noriskclient.dev"), None);
    assert_eq!(normalize_dev_server("feature.dev_eloper.noriskclient.dev"), None);
    assert_eq!(normalize_dev_server("dev.example.com/path"), None);
    assert_eq!(normalize_dev_server("localhost:99999"), None);
    assert_eq!(normalize_dev_server("localhost:"), None);
    assert_eq!(normalize_dev_server(""), None);
}

#[test]
fn the_usual_naming_is_only_a_hint() {
    assert!(is_conventional_dev_server("feature.developer.noriskclient.dev"));
    assert!(!is_conventional_dev_server("developer.noriskclient.dev"));
    assert!(!is_conventional_dev_server("feature.developer.noriskclient.dev.example.com"));
    assert!(!is_conventional_dev_server("dev.example.com"));
}

#[test]
fn the_launcher_accepts_exactly_the_hosts_the_window_accepts() {
    let hosts: std::collections::BTreeMap<String, Option<String>> =
        serde_json::from_str(include_str!("../fixtures/dev_server_hosts.json")).unwrap();
    for (typed, expected) in hosts {
        assert_eq!(normalize_dev_server(&typed), expected, "{typed:?}");
    }
}
