use noriskclient_launcher_v3_lib::minecraft::downloads::mc_natives_download::MinecraftNativesDownloadService;
use noriskclient_launcher_v3_lib::minecraft::dto::piston_meta::Library;
use std::future::ready;
use std::io::Write;
use std::path::{Path, PathBuf};
use tokio::sync::Mutex;

const VERSION: &str = "1.21.11";
const UNPACKED_BY_US: &str = "windows/x64/org/lwjgl/lwjgl.dll";
const SHADERC: &str = "lwjgl/shaderc.dll";

static ONE_START_AT_A_TIME: Mutex<()> = Mutex::const_new(());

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

fn shaderc(sha1: &str) -> Vec<Library> {
    vec![serde_json::from_value(serde_json::json!({
        "name": "org.lwjgl:lwjgl-shaderc:3.4.3:natives-windows",
        "downloads": { "artifact": { "sha1": sha1, "size": 1, "url": "https://libraries.minecraft.net/shaderc.jar" } },
    }))
    .unwrap()]
}

fn natives_unpacked_by_the_launcher(jar: &Path, content: &str) -> Vec<Library> {
    let mut archive = zip::ZipWriter::new(std::fs::File::create(jar).unwrap());
    for (name, content) in [("lwjgl64.dll", content), ("META-INF/MANIFEST.MF", "manifest")] {
        archive.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
        archive.write_all(content.as_bytes()).unwrap();
    }
    archive.finish().unwrap();
    let native = serde_json::json!({
        "sha1": content, "size": 1, "url": format!("https://libraries.minecraft.net/{}", jar.display()),
    });
    vec![serde_json::from_value(serde_json::json!({
        "name": "org.lwjgl.lwjgl:lwjgl-platform:2.9.4",
        "natives": { "windows": "natives", "linux": "natives", "osx": "natives" },
        "extract": { "exclude": ["META-INF/"] },
        "downloads": { "classifiers": { "natives": native } },
    }))
    .unwrap()]
}

fn service_in(base: &Path) -> MinecraftNativesDownloadService {
    MinecraftNativesDownloadService::in_directory(base.to_path_buf())
}

async fn start(service: &MinecraftNativesDownloadService, libraries: &[Library], is_version_running: bool) -> PathBuf {
    service.prepare_for_launch(libraries, VERSION, true, ready(is_version_running)).await.unwrap();
    service.natives_dir(libraries, VERSION)
}

#[tokio::test]
async fn natives_that_lwjgl_unpacks_itself_are_left_to_lwjgl() {
    let base = tempfile::tempdir().unwrap();
    let service = service_in(base.path());
    let natives = service.natives_dir(&self_extracting_natives(), VERSION);

    service.extract_natives(&self_extracting_natives(), VERSION, true).await.unwrap();

    let folders = std::fs::read_dir(&natives).unwrap().filter(|entry| entry.as_ref().unwrap().path().is_dir()).count();
    assert_eq!(folders, 0);
}

#[tokio::test]
async fn files_of_an_older_launcher_are_removed_and_those_of_the_game_are_kept() {
    let _turn = ONE_START_AT_A_TIME.lock().await;
    let base = tempfile::tempdir().unwrap();
    let old = base.path().join(VERSION);
    write(&old.join(UNPACKED_BY_US), "old");
    write(&old.join("lwjgl.dll"), "old");
    let service = service_in(base.path());

    let natives = start(&service, &self_extracting_natives(), false).await;
    assert!(!old.join("windows").exists());
    assert!(!old.join("lwjgl.dll").exists());

    write(&natives.join("lwjgl.dll"), "unpacked by the game");
    start(&service, &self_extracting_natives(), false).await;
    assert!(natives.join("lwjgl.dll").exists());
}

#[tokio::test]
async fn changed_natives_never_meet_the_file_a_running_game_holds() {
    let _turn = ONE_START_AT_A_TIME.lock().await;
    let base = tempfile::tempdir().unwrap();
    let service = service_in(base.path());
    let running = start(&service, &shaderc("old"), false).await;
    write(&running.join(SHADERC), "old");

    let next = start(&service, &shaderc("new"), true).await;

    assert!(!next.join(SHADERC).exists());
    assert_eq!(std::fs::read_to_string(running.join(SHADERC)).unwrap(), "old");
}

#[tokio::test]
async fn outdated_natives_are_removed_once_no_game_of_the_version_runs() {
    let _turn = ONE_START_AT_A_TIME.lock().await;
    let base = tempfile::tempdir().unwrap();
    let service = service_in(base.path());
    let old = start(&service, &shaderc("old"), false).await;
    let other_version = base.path().join("1.8.9").join("lwjgl64.dll");
    write(&other_version, "other");

    let new = start(&service, &shaderc("new"), false).await;

    assert!(!old.exists());
    assert!(new.is_dir());
    assert!(other_version.exists());
}

#[tokio::test]
async fn natives_of_a_game_that_is_still_starting_are_kept() {
    let _turn = ONE_START_AT_A_TIME.lock().await;
    let base = tempfile::tempdir().unwrap();
    let service = service_in(base.path());
    let starting = service.prepare_for_launch(&shaderc("old"), VERSION, true, ready(false)).await.unwrap();
    let old = service.natives_dir(&shaderc("old"), VERSION);

    start(&service, &shaderc("new"), false).await;
    assert!(old.exists());

    drop(starting);
    start(&service, &shaderc("new"), false).await;
    assert!(!old.exists());
}

#[cfg(unix)]
#[tokio::test]
async fn outdated_natives_that_cannot_be_removed_do_not_stop_the_start() {
    let _turn = ONE_START_AT_A_TIME.lock().await;
    use std::os::unix::fs::PermissionsExt;
    let base = tempfile::tempdir().unwrap();
    let service = service_in(base.path());
    let locked = start(&service, &shaderc("old"), false).await.join("lwjgl");
    write(&locked.join("shaderc.dll"), "old");
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o555)).unwrap();

    let new = start(&service, &shaderc("new"), false).await;

    if locked.exists() {
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    write(&new.join(SHADERC), "new");
}

#[tokio::test]
async fn natives_of_old_versions_are_unpacked_and_left_alone_while_they_are_intact() {
    let _turn = ONE_START_AT_A_TIME.lock().await;
    let base = tempfile::tempdir().unwrap();
    let service = service_in(base.path());
    let libraries = natives_unpacked_by_the_launcher(&base.path().join("lwjgl-platform.jar"), "lwjgl");
    let natives = start(&service, &libraries, false).await;
    let library = natives.join("lwjgl64.dll");
    assert_eq!(std::fs::read_to_string(&library).unwrap(), "lwjgl");
    assert!(!natives.join("META-INF").exists());

    let unpacked = std::fs::metadata(&library).unwrap().modified().unwrap();
    service.extract_natives(&libraries, VERSION, false).await.unwrap();
    assert_eq!(std::fs::metadata(&library).unwrap().modified().unwrap(), unpacked);

    write(&library, "broken");
    service.extract_natives(&libraries, VERSION, false).await.unwrap();
    assert_eq!(std::fs::read_to_string(&library).unwrap(), "lwjgl");
}
