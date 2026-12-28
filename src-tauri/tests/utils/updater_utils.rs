use noriskclient_launcher_v3_lib::utils::updater_utils::linux_update_target;
use tauri::utils::config::BundleType;

#[test]
fn an_appimage_updates_itself_whatever_it_was_bundled_as() {
    assert_eq!(linux_update_target(true, None), Some("{{target}}"));
    assert_eq!(linux_update_target(true, Some(BundleType::Deb)), Some("{{target}}"));
}

#[test]
fn deb_and_rpm_installs_get_their_own_package() {
    assert_eq!(linux_update_target(false, Some(BundleType::Deb)), Some("debian"));
    assert_eq!(linux_update_target(false, Some(BundleType::Rpm)), Some("rpm"));
}

#[test]
fn flatpak_and_self_built_installs_leave_updates_to_the_package_manager() {
    assert_eq!(linux_update_target(false, None), None);
}
