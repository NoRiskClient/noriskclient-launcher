use axum::http::StatusCode;
use axum::routing::get;
use axum::Router;
use noriskclient_launcher_v3_lib::minecraft::downloads::copied_mods;
use noriskclient_launcher_v3_lib::minecraft::downloads::forge_libraries_download::{
    fetch_forgeloader_resolution, forgeloader_minecraft_version, has_forgeloader, legacy_library_path, required_java,
};
use noriskclient_launcher_v3_lib::minecraft::downloads::mod_resolver::TargetMod;
use noriskclient_launcher_v3_lib::minecraft::dto::forge_meta::ForgeVersion;
use noriskclient_launcher_v3_lib::minecraft::launch::forge_arguments::ForgeArguments;
use noriskclient_launcher_v3_lib::minecraft::modloader::forge_installer::{
    predates_java_8, replace_outdated_libraries,
};
use std::path::{Path, PathBuf};

fn forge_with(launchwrapper: &str) -> ForgeVersion {
    serde_json::from_value(serde_json::json!({
        "id": "Forge", "time": "", "releaseTime": "", "type": "release",
        "mainClass": "net.minecraft.launchwrapper.Launch",
        "libraries": [{"name": "lzma:lzma:0.0.1"}, {"name": format!("net.minecraft:launchwrapper:{launchwrapper}")}],
    }))
    .unwrap()
}

fn names(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|name| !name.starts_with('.'))
        .collect();
    names.sort();
    names
}

fn cached_mod(cache: &Path, name: &str) -> TargetMod {
    let cache_path = cache.join(name);
    std::fs::write(&cache_path, "managed").unwrap();
    TargetMod { filename: name.to_string(), cache_path, sha1: None }
}

#[test]
fn a_version_file_without_a_parent_version_is_read() {
    assert_eq!(forge_with("1.8").libraries.len(), 2);
}

#[test]
fn only_forge_builds_with_an_old_launchwrapper_need_help_on_java_8() {
    assert!(predates_java_8(&forge_with("1.3")) && predates_java_8(&forge_with("1.9")));
    assert!(!predates_java_8(&forge_with("1.11")) && !predates_java_8(&forge_with("1.12")));
}

#[test]
fn the_forge_jar_is_found_where_the_installer_is_unpacked() {
    assert_eq!(
        legacy_library_path("net.minecraftforge:minecraftforge:9.11.1.1345", "1.6.4-9.11.1.1345").as_deref(),
        Some("net/minecraftforge/forge/1.6.4-9.11.1.1345/minecraftforge-universal-1.6.4-9.11.1.1345.jar"),
    );
    assert_eq!(
        legacy_library_path("net.minecraftforge:forge:1.7.2-10.12.2.1161-mc172", "1.7.2-10.12.2.1161-mc172").as_deref(),
        Some("net/minecraftforge/forge/1.7.2-10.12.2.1161-mc172/forge-1.7.2-10.12.2.1161-mc172-universal.jar"),
    );
    assert_eq!(
        legacy_library_path("lzma:lzma:0.0.1", "1.6.4-9.11.1.1345").as_deref(),
        Some("lzma/lzma/0.0.1/lzma-0.0.1.jar"),
    );
}

#[test]
fn only_versions_before_1_7_10_run_without_the_forgeloader() {
    assert!(!has_forgeloader("1.5.2") && !has_forgeloader("1.6.4") && !has_forgeloader("1.7.2"));
    assert!(has_forgeloader("1.7.10") && has_forgeloader("1.8.9") && has_forgeloader("26.4.1"));
}

#[test]
fn forge_builds_without_the_new_locator_use_the_forgeloader_of_1_17_1() {
    for (minecraft, forge, expected) in [
        ("1.18", "1.18-38.0.17", "1.17.1"),
        ("1.18.1", "1.18.1-39.1.0", "1.17.1"),
        ("1.18.2", "1.18.2-40.0.0", "1.17.1"),
        ("1.18.2", "1.18.2-40.1.59", "1.17.1"),
        ("1.18.2", "1.18.2-40.1.60", "1.18.2"),
        ("1.18.2", "1.18.2-40.3.12", "1.18.2"),
        ("1.19", "1.19-41.0.33", "1.17.1"),
        ("1.19", "1.19-41.0.34", "1.19"),
        ("1.19", "1.19-41.1.0", "1.19"),
        ("1.19.2", "1.19.2-43.0.0", "1.19.2"),
    ] {
        assert_eq!(forgeloader_minecraft_version("forge", minecraft, Some(forge)), expected, "{forge}");
    }
    assert_eq!(forgeloader_minecraft_version("forge", "1.18.2", None), "1.18.2");
    assert_eq!(forgeloader_minecraft_version("neoforge", "1.21.1", Some("21.1.1")), "1.21.1");
}

async fn forgeloader_service_answering(status: StatusCode, body: &'static str) -> String {
    let app = Router::new().route("/", get(move || async move { (status, body) }));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    url
}

#[tokio::test]
async fn a_missing_forgeloader_is_not_an_error_but_a_broken_service_is() {
    let missing = forgeloader_service_answering(StatusCode::NOT_FOUND, "").await;
    assert!(fetch_forgeloader_resolution(&missing, "forge", "1.20.4").await.unwrap().is_none());

    let broken = forgeloader_service_answering(StatusCode::BAD_GATEWAY, "").await;
    assert!(fetch_forgeloader_resolution(&broken, "forge", "1.20.4").await.is_err());

    let known = forgeloader_service_answering(StatusCode::OK, r#"{"artifact_version":"1","download_url":"u"}"#).await;
    let found = fetch_forgeloader_resolution(&known, "forge", "1.20.1").await.unwrap().unwrap();
    assert_eq!(found.artifact_version, "1");
}

#[tokio::test]
async fn copied_mods_disappear_again_and_own_mods_stay() {
    let root = tempfile::tempdir().unwrap();
    let (cache, mods) = (root.path().join("cache"), root.path().join("mods"));
    std::fs::create_dir_all(&cache).unwrap();
    std::fs::create_dir_all(&mods).unwrap();
    std::fs::write(mods.join("own.jar"), "own").unwrap();
    std::fs::write(mods.join("both.jar"), "own").unwrap();

    let managed = [cached_mod(&cache, "managed.jar"), cached_mod(&cache, "both.jar")];
    copied_mods::copy(&managed, &mods).await.unwrap();
    assert_eq!(names(&mods), ["both.jar", "managed.jar", "own.jar"]);
    assert_eq!(std::fs::read_to_string(mods.join("both.jar")).unwrap(), "own");

    copied_mods::remove(&mods).await;
    assert_eq!(names(&mods), ["both.jar", "own.jar"]);
}

fn forge_jvm_arguments(main_class: &str, jvm: &[&str]) -> Vec<String> {
    let version: ForgeVersion = serde_json::from_value(serde_json::json!({
        "id": "Forge", "time": "", "releaseTime": "", "type": "release",
        "mainClass": main_class, "libraries": [], "arguments": {"game": [], "jvm": jvm},
    }))
    .unwrap();
    ForgeArguments::get_jvm_arguments(&version, &PathBuf::from("/launcher/libraries"), "1.20.3")
}

#[test]
fn forge_1_20_3_learns_where_the_libraries_are() {
    let bootstrap = "net.minecraftforge.bootstrap.ForgeBootstrap";
    assert_eq!(
        forge_jvm_arguments(bootstrap, &["-Djava.net.preferIPv6Addresses=system"]),
        ["-Djava.net.preferIPv6Addresses=system", "-DlibraryDirectory=/launcher/libraries"],
    );
    assert_eq!(
        forge_jvm_arguments(bootstrap, &["-DlibraryDirectory=${library_directory}"]),
        ["-DlibraryDirectory=/launcher/libraries"],
    );
    assert!(forge_jvm_arguments("cpw.mods.modlauncher.Launcher", &[]).is_empty());
}

fn modlauncher_used_for(declared: &str) -> (String, String) {
    let path = format!("cpw/mods/modlauncher/{declared}/modlauncher-{declared}.jar");
    let mut version: ForgeVersion = serde_json::from_value(serde_json::json!({
        "id": "Forge", "time": "", "releaseTime": "", "type": "release",
        "mainClass": "cpw.mods.modlauncher.Launcher",
        "libraries": [
            {"name": "cpw.mods:grossjava9hacks:1.3.3"},
            {
                "name": format!("cpw.mods:modlauncher:{declared}"),
                "downloads": {"artifact": {"path": path, "url": path, "sha1": "declared", "size": 1}},
            },
        ],
    }))
    .unwrap();
    replace_outdated_libraries(&mut version);
    assert_eq!(version.libraries.len(), 2);
    assert_eq!(version.libraries[0].name, "cpw.mods:grossjava9hacks:1.3.3");
    let library = version.libraries.remove(1);
    (library.name, library.downloads.unwrap().artifact.unwrap().path)
}

#[test]
fn only_a_modlauncher_that_breaks_on_a_current_java_8_is_replaced() {
    let used = |version: &str| {
        (
            format!("cpw.mods:modlauncher:{version}"),
            format!("cpw/mods/modlauncher/{version}/modlauncher-{version}.jar"),
        )
    };
    for broken in ["8.0.4", "8.0.6", "8.0.9"] {
        assert_eq!(modlauncher_used_for(broken), used("8.1.3"));
    }
    for working in ["4.1.0", "5.1.2", "7.0.1", "8.1.3", "9.0.7", "10.0.9"] {
        assert_eq!(modlauncher_used_for(working), used(working));
    }
}

#[test]
fn forge_1_17_1_gets_the_java_its_forgeloader_needs() {
    assert_eq!(required_java("forge", "1.17.1", 16), 17);
    assert_eq!(required_java("fabric", "1.17.1", 16), 16);
    assert_eq!(required_java("forge", "1.16.5", 8), 8);
    assert_eq!(required_java("forge", "1.20.6", 21), 21);
}

#[test]
fn an_old_securejarhandler_is_replaced_in_the_libraries_and_on_the_module_path() {
    let used = |declared: &str| {
        let path = |version: &str| format!("cpw/mods/securejarhandler/{version}/securejarhandler-{version}.jar");
        let mut version: ForgeVersion = serde_json::from_value(serde_json::json!({
            "id": "Forge", "time": "", "releaseTime": "", "type": "release",
            "mainClass": "cpw.mods.bootstraplauncher.BootstrapLauncher",
            "libraries": [{"name": format!("cpw.mods:securejarhandler:{declared}")}],
            "arguments": {"jvm": ["-p", format!("${{library_directory}}/{}", path(declared))]},
        }))
        .unwrap();
        replace_outdated_libraries(&mut version);
        (version.libraries.remove(0).name, version.arguments.unwrap().jvm.remove(1))
    };
    let expected = |version: &str| {
        (
            format!("cpw.mods:securejarhandler:{version}"),
            format!("${{library_directory}}/cpw/mods/securejarhandler/{version}/securejarhandler-{version}.jar"),
        )
    };
    assert_eq!(used("0.9.46"), expected("0.9.54"));
    for working in ["0.9.54", "1.0.8", "2.1.10"] {
        assert_eq!(used(working), expected(working));
    }
}

#[test]
fn the_first_forge_1_17_1_builds_find_the_classpath_and_ignore_the_minecraft_jar() {
    let bootstrap = "cpw.mods.bootstraplauncher.BootstrapLauncher";
    assert_eq!(
        forge_jvm_arguments(bootstrap, &["-DlegacyClassPath=${classpath}", "-DignoreList=asm,forge-"]),
        ["-DignoreList=asm,forge-,1.20.3.jar"],
    );
    assert_eq!(
        forge_jvm_arguments(bootstrap, &["-DignoreList=asm,${version_name}.jar"]),
        ["-DignoreList=asm,1.20.3.jar"],
    );
}

#[test]
fn a_nashorn_that_breaks_on_java_17_is_replaced() {
    let mut version: ForgeVersion = serde_json::from_value(serde_json::json!({
        "id": "Forge", "time": "", "releaseTime": "", "type": "release",
        "mainClass": "cpw.mods.bootstraplauncher.BootstrapLauncher",
        "libraries": [{"name": "org.openjdk.nashorn:nashorn-core:15.1.1"}],
    }))
    .unwrap();
    replace_outdated_libraries(&mut version);
    let library = version.libraries.remove(0);
    assert_eq!(library.name, "org.openjdk.nashorn:nashorn-core:15.3");
    assert_eq!(
        library.downloads.unwrap().artifact.unwrap().path,
        "org/openjdk/nashorn/nashorn-core/15.3/nashorn-core-15.3.jar",
    );
}
