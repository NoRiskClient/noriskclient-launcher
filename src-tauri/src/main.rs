// Prevents additional console window on Windows in release, DO NOT REMOVE!!
#![cfg_attr(
    all(not(debug_assertions), target_os = "windows"),
    windows_subsystem = "windows"
)]

fn main() {
    #[cfg(target_os = "macos")]
    noriskclient_launcher_v3_lib::restart_without_rosetta();
    #[cfg(desktop)]
    if noriskclient_launcher_v3_lib::handle_sandbox_helper() {
        return;
    }
    noriskclient_launcher_v3_lib::run()
}
