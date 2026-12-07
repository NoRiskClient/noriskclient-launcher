#![cfg(target_os = "linux")]

use noriskclient_launcher_v3_lib::utils::appimage_env::overrides;

#[test]
fn strips_only_the_appimage_entries() {
    let vars = [
        ("LD_LIBRARY_PATH", "/tmp/.mount_x/usr/lib/:/tmp/.mount_x/usr/lib64"),
        ("XDG_DATA_DIRS", "/tmp/.mount_x/usr/share:/usr/share:/usr/local/share"),
        ("GST_PLUGIN_SYSTEM_PATH_1_0", "/tmp/.mount_x/usr/lib/gstreamer-1.0"),
        ("HOME", "/home/player"),
        ("APPIMAGE", "/home/player/NoRisk.AppImage"),
    ]
    .map(|(key, value)| (key.into(), value.into()));
    let mut found = overrides("/tmp/.mount_x/", vars.into_iter());
    found.sort();
    assert_eq!(
        found,
        vec![
            ("GST_PLUGIN_SYSTEM_PATH_1_0".into(), None),
            ("LD_LIBRARY_PATH".into(), None),
            ("XDG_DATA_DIRS".into(), Some("/usr/share:/usr/local/share".into())),
        ]
    );
}
