use noriskclient_launcher_v3_lib::minecraft::downloads::switched_off_mods::put_aside;
use noriskclient_launcher_v3_lib::state::profile_state::Mod;
use std::path::Path;

fn profile_mod(file_name: &str, enabled: bool) -> Mod {
    serde_json::from_value(serde_json::json!({
        "source": {"type": "local", "file_name": file_name},
        "enabled": enabled,
    }))
    .unwrap()
}

fn names(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

async fn mods_folder_after_launch(files: &[&str], mods: &[Mod]) -> Vec<String> {
    let dir = tempfile::tempdir().unwrap();
    for file in files {
        std::fs::write(dir.path().join(file), "jar").unwrap();
    }
    put_aside(mods, &[dir.path().join("missing"), dir.path().to_path_buf()]).await;
    names(dir.path())
}

#[tokio::test]
async fn a_switched_off_mod_is_switched_off_in_the_mods_folder_too() {
    let mods = [profile_mod("off.jar", false), profile_mod("on.jar", true)];
    assert_eq!(
        mods_folder_after_launch(&["off.jar", "on.jar", "own.jar"], &mods).await,
        ["off.jar.disabled", "on.jar", "own.jar"]
    );
}

#[tokio::test]
async fn a_file_that_another_entry_still_uses_stays() {
    let mods = [profile_mod("both.jar", false), profile_mod("both.jar", true)];
    assert_eq!(mods_folder_after_launch(&["both.jar"], &mods).await, ["both.jar"]);
}
