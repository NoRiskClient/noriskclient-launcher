#![cfg(target_os = "linux")]

use noriskclient_launcher_v3_lib::utils::game_detect::linux::x11;

#[test]
#[ignore = "needs an X server with a window manager"]
fn lists_x11_windows_with_their_owner() {
    let windows = x11::windows().expect("an X server");
    for (pid, title, focused) in &windows {
        println!("{pid} {focused} {}", title.replace('\u{1f}', " | "));
    }
    assert!(windows.iter().all(|(pid, _, _)| *pid > 0));
}
