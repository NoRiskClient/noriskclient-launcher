use noriskclient_launcher_v3_lib::minecraft::downloads::mc_natives_download::MinecraftNativesDownloadService;
use noriskclient_launcher_v3_lib::minecraft::dto::piston_meta::Library;
use std::path::Path;

const VERSION: &str = "1.21.11";
const UNPACKED_BY_US: &str = "windows/x64/org/lwjgl/lwjgl.dll";

fn self_extracting_natives() -> Vec<Library> {
    let library = |platform: &str| {
        serde_json::json!({
            "name": format!("org.lwjgl:lwjgl:3.3.3:natives-{platform}"),
            "downloads": { "artifact": {
                "path": format!("org/lwjgl/lwjgl/3.3.3/lwjgl-3.3.3-natives-{platform}.jar"),
                "sha1": "a5ed18a2b82fc91b81f40d717cb1f64c9dcb0540",
                "size": 165442,
                "url": format!("https://libraries.minecraft.net/org/lwjgl/lwjgl/3.3.3/lwjgl-3.3.3-natives-{platform}.jar"),
            }},
        })
    };
    ["windows", "linux", "macos", "macos-arm64"]
        .map(|platform| serde_json::from_value(library(platform)).unwrap())
        .into()
}

fn write(path: &Path, content: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, content).unwrap();
}

#[tokio::test]
async fn natives_that_lwjgl_unpacks_itself_are_left_to_lwjgl() {
    let base = tempfile::tempdir().unwrap();
    let natives = base.path().join(VERSION);
    let service = MinecraftNativesDownloadService::in_directory(base.path().to_path_buf());

    service.extract_natives(&self_extracting_natives(), VERSION, true).await.unwrap();

    let folders = std::fs::read_dir(&natives).unwrap().filter(|entry| entry.as_ref().unwrap().path().is_dir()).count();
    assert_eq!(folders, 0);
}

#[tokio::test]
async fn natives_unpacked_by_an_older_launcher_are_removed_once() {
    let base = tempfile::tempdir().unwrap();
    let natives = base.path().join(VERSION);
    write(&natives.join(UNPACKED_BY_US), "old");
    write(&natives.join(".natives_hash"), &format!("a5ed18a2b82fc91b81f40d717cb1f64c9dcb0540\n{UNPACKED_BY_US}:3"));
    let service = MinecraftNativesDownloadService::in_directory(base.path().to_path_buf());

    service.extract_natives(&self_extracting_natives(), VERSION, true).await.unwrap();
    assert!(!natives.join("windows").exists());

    write(&natives.join("lwjgl.dll"), "unpacked by the game");
    service.extract_natives(&self_extracting_natives(), VERSION, true).await.unwrap();
    assert!(natives.join("lwjgl.dll").exists());
}
