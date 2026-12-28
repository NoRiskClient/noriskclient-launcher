use std::path::Path;

use noriskclient_launcher_v3_lib::utils::deep_link_entry_linux::with_icon;

const ICON: &str = "/home/player/.local/share/noriskclientv3/icon.png";

#[test]
fn an_entry_without_an_icon_gets_one_and_keeps_its_keys() {
    let entry = "[Desktop Entry]\nExec=\"/usr/bin/launcher\" %u\nMimeType=x-scheme-handler/norisk\n";
    assert_eq!(
        with_icon(entry, Path::new(ICON)).unwrap(),
        format!("[Desktop Entry]\nIcon={ICON}\nExec=\"/usr/bin/launcher\" %u\nMimeType=x-scheme-handler/norisk\n")
    );
}

#[test]
fn an_icon_that_is_already_there_stays() {
    assert_eq!(with_icon("[Desktop Entry]\nIcon=custom\n", Path::new(ICON)), None);
}
