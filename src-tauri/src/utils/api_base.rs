use log::{info, warn};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::RwLock;

pub const PROD_DOMAIN: &str = "norisk.gg";
pub const STAGING_DOMAIN: &str = "noriskclient.dev";
const MEDIA: &str = "media";
const BASE_VAR: &str = "NRC_API_BASE";
const WS_VAR: &str = "NRC_WS_BASE";

static DEV_SERVER: RwLock<Option<String>> = RwLock::new(None);
static ACCOUNT_NEEDS_STAGING: AtomicBool = AtomicBool::new(false);

pub fn set_account_needs_staging(needed: bool) {
    ACCOUNT_NEEDS_STAGING.store(needed, Ordering::SeqCst);
}

pub fn account_needs_staging() -> bool {
    ACCOUNT_NEEDS_STAGING.load(Ordering::SeqCst)
}

pub fn set_dev_server(dev_server: Option<&str>) {
    let dev_server = dev_server.and_then(normalize_dev_server);
    if let Ok(mut current) = DEV_SERVER.write() {
        if *current != dev_server {
            info!("[API] Dev server -> {}", dev_server.as_deref().unwrap_or("none (staging)"));
            if let Some(host) = dev_server.as_deref().filter(|host| !is_conventional_dev_server(host)) {
                warn!("[API] Dev server {host} is not under <what>.<developer>.{STAGING_DOMAIN}");
            }
            *current = dev_server;
        }
    }
}

pub fn normalize_dev_server(raw: &str) -> Option<String> {
    let host = raw.trim().to_ascii_lowercase();
    let host = host.strip_prefix("https://").or_else(|| host.strip_prefix("http://")).unwrap_or(&host).trim_end_matches('/');
    let (name, port) = match host.rsplit_once(':') {
        Some((name, port)) => (name, Some(port)),
        None => (host, None),
    };
    let valid_port = port.map_or(true, |p| {
        p.len() <= 5 && p.chars().all(|c| c.is_ascii_digit()) && p.parse::<u16>().is_ok_and(|port| port > 0)
    });
    let is_ip = name.rsplit('.').next().is_some_and(|label| label.chars().all(|c| c.is_ascii_digit()));
    let valid_name = !name.is_empty()
        && name.split('.').all(|label| {
            !label.is_empty() && label.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        });
    (valid_name && valid_port && !is_ip).then(|| host.to_string())
}

pub fn is_conventional_dev_server(host: &str) -> bool {
    host.strip_suffix(STAGING_DOMAIN)
        .and_then(|name| name.strip_suffix('.'))
        .is_some_and(|name| name.split('.').count() >= 2)
}

pub fn hosted_domain(is_experimental: bool, dev_server: Option<&str>) -> String {
    match (is_experimental, dev_server) {
        (false, _) => PROD_DOMAIN.to_string(),
        (true, Some(dev_server)) => dev_server.to_string(),
        (true, None) => STAGING_DOMAIN.to_string(),
    }
}

pub fn domain(is_experimental: bool) -> String {
    let dev_server = DEV_SERVER.read().ok().and_then(|current| current.clone());
    hosted_domain(is_experimental, dev_server.as_deref())
}

pub fn service_base(is_experimental: bool, service: &str) -> String {
    format!("https://{service}.{}/api/v1", domain(is_experimental))
}

pub fn resolve_api_base(is_experimental: bool, override_base: Option<&str>) -> String {
    match non_empty(override_base) {
        Some(base) => base.trim_end_matches('/').to_string(),
        None => service_base(is_experimental, "api"),
    }
}

pub fn resolve_api_url(
    is_experimental: bool,
    path: &str,
    override_base: Option<&str>,
    service_override: Option<&str>,
) -> String {
    join(
        &resolve_api_base(is_experimental, non_empty(service_override).or(override_base)),
        path,
    )
}

pub fn resolve_ws_base(http_base: &str, ws_override: Option<&str>) -> String {
    if let Some(ws) = non_empty(ws_override) {
        return ws.trim_end_matches('/').to_string();
    }
    let base = http_base.trim_end_matches('/');
    if let Some(rest) = base.strip_prefix("https://") {
        format!("wss://{rest}")
    } else if let Some(rest) = base.strip_prefix("http://") {
        format!("ws://{rest}")
    } else {
        base.to_string()
    }
}

pub fn service_of(path: &str) -> &str {
    path.trim_start_matches('/').split(['/', '?']).next().unwrap_or_default()
}

pub fn service_env_var(path: &str) -> String {
    format!("{BASE_VAR}_{}", service_of(path).to_ascii_uppercase())
}

pub fn api_url(is_experimental: bool, path: &str) -> String {
    resolve_api_url(
        is_experimental,
        path,
        env_override(BASE_VAR).as_deref(),
        env_override(&service_env_var(path)).as_deref(),
    )
}

pub fn resolve_media_url(is_experimental: bool, override_base: Option<&str>, service_override: Option<&str>) -> String {
    match non_empty(service_override).or(non_empty(override_base)) {
        Some(base) => join(base, MEDIA),
        None => join(&service_base(is_experimental, "ugc"), MEDIA),
    }
}

pub fn media_url(is_experimental: bool) -> String {
    resolve_media_url(
        is_experimental,
        env_override(BASE_VAR).as_deref(),
        env_override(&service_env_var(MEDIA)).as_deref(),
    )
}

pub fn ws_url(is_experimental: bool, path: &str) -> String {
    let ws_override = env_override(WS_VAR).map(|ws| join(&ws, path));
    resolve_ws_base(&api_url(is_experimental, path), ws_override.as_deref())
}

pub fn log_active_overrides() {
    if !cfg!(debug_assertions) {
        return;
    }
    for (name, value) in std::env::vars() {
        if name.starts_with(BASE_VAR) || name == WS_VAR {
            if let Some(url) = non_empty(Some(&value)) {
                info!("[API] {name} -> {url}");
            }
        }
    }
    if let Some(spec) = non_empty(option_env!("NRC_API_OVERRIDES")) {
        info!("[API] NRC_API_OVERRIDES (build) -> {spec}");
    }
}

fn env_override(name: &str) -> Option<String> {
    if !cfg!(debug_assertions) {
        return None;
    }
    std::env::var(name)
        .ok()
        .filter(|value| !value.trim().is_empty())
        .or_else(|| baked_override(option_env!("NRC_API_OVERRIDES"), name))
}

pub fn baked_override(spec: Option<&str>, name: &str) -> Option<String> {
    spec?
        .split(';')
        .filter_map(|entry| entry.split_once('='))
        .find(|(key, _)| key.trim() == name)
        .and_then(|(_, value)| non_empty(Some(value)))
        .map(str::to_string)
}

fn join(base: &str, path: &str) -> String {
    format!("{}/{}", base.trim_end_matches('/'), path.trim_start_matches('/'))
}

fn non_empty(value: Option<&str>) -> Option<&str> {
    value.map(str::trim).filter(|value| !value.is_empty())
}
