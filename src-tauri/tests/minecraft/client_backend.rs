use noriskclient_launcher_v3_lib::minecraft::launch::launcher::point_client_at_backend;
use std::ffi::OsStr;
use std::process::Command;

fn passed_domain(domain: &str) -> Option<Option<String>> {
    let mut command = Command::new("java");
    point_client_at_backend(&mut command, domain);
    let passed = command
        .get_envs()
        .find(|(key, _)| *key == OsStr::new("NORISK_DOMAIN"))
        .map(|(_, value)| value.map(|value| value.to_string_lossy().into_owned()));
    passed
}

#[test]
fn the_client_is_told_about_the_dev_server() {
    let dev = "feature.developer.noriskclient.dev";
    assert_eq!(passed_domain(dev), Some(Some(dev.to_string())));
}

#[test]
fn a_domain_left_over_in_the_environment_never_reaches_the_client() {
    assert_eq!(passed_domain("norisk.gg"), Some(None));
    assert_eq!(passed_domain("noriskclient.dev"), Some(None));
}
