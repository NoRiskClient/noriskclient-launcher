#![cfg(target_os = "linux")]

use axum::extract::Query;
use axum::http::StatusCode;
use axum::routing::get;
use axum::{Json, Router};
use flate2::{write::GzEncoder, Compression};
use noriskclient_launcher_v3_lib::minecraft::downloads::java_download::{
    java_architecture, resolve_zulu_url, JavaDownloadService, JavaRuntime,
};
use noriskclient_launcher_v3_lib::minecraft::dto::JavaDistribution;
use noriskclient_launcher_v3_lib::utils::system_info::{Architecture, OperatingSystem, ARCHITECTURE};
use std::collections::HashMap;
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

const MODULES: &str = "lib/modules";
const JVM_CONFIG: &str = "lib/jvm.cfg";
const CHECKSUM_FILE: &str = "lib/classes.sha1";
const SECURITY_CONFIG: &str = "conf/security/java.security";
const JAVA_8_SECURITY_CONFIG: &str = "lib/security/java.security";
const OLD_ARCHIVE: &str = "java.tar.gz";

struct Installation {
    base: tempfile::TempDir,
    service: JavaDownloadService,
    runtime: JavaRuntime,
}

impl Installation {
    fn empty() -> Self {
        let base = tempfile::tempdir().unwrap();
        let service = JavaDownloadService::with_path(base.path().to_path_buf());
        let runtime = service.runtime(&JavaDistribution::Zulu, 21, ARCHITECTURE);
        Self { base, service, runtime }
    }

    fn installed_by_an_older_launcher(files: &[(&str, Vec<u8>)]) -> Self {
        let installation = Self::empty();
        for (name, content) in files {
            let path = installation.file(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, content).unwrap();
        }
        installation
    }

    async fn install(&self, name: &str, content: &[u8]) -> bool {
        let archive = self.base.path().join(name);
        std::fs::write(&archive, content).unwrap();
        self.service.install_archive(&archive, &self.runtime).await.is_ok()
    }

    async fn find(&self) -> Option<PathBuf> {
        self.service.find_intact_java(&self.runtime).await
    }

    fn file(&self, relative: &str) -> PathBuf {
        self.runtime.dirs[0].join(relative)
    }

    fn leftovers(&self) -> Vec<String> {
        std::fs::read_dir(self.base.path())
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .filter(|name| name.ends_with(".partial") || name.ends_with(".old"))
            .collect()
    }
}

fn modules() -> Vec<u8> {
    let content = [7u8; 500];
    let location = [5 << 3, 100, 7 << 3 | 1, 1, 144, 0];
    let mut file = Vec::new();
    for field in [0xCAFE_DADA, 1 << 16, 0, 1, 1, location.len() as u32, 1] {
        file.extend(u32::to_le_bytes(field));
    }
    file.extend([0; 8]);
    file.extend(location);
    file.push(0);
    file.extend(content);
    file
}

fn java_21() -> Vec<(&'static str, Vec<u8>)> {
    vec![
        ("bin/java", b"binary".to_vec()),
        (MODULES, modules()),
        (JVM_CONFIG, b"-server KNOWN".to_vec()),
        (SECURITY_CONFIG, b"security.provider.1=SUN".to_vec()),
    ]
}

fn java_8() -> Vec<(&'static str, Vec<u8>)> {
    vec![
        ("bin/java", b"binary".to_vec()),
        ("lib/rt.jar", zip(&[("java/lang/Object.class", vec![1])])),
        ("lib/amd64/jvm.cfg", b"-server KNOWN".to_vec()),
        (JAVA_8_SECURITY_CONFIG, b"security.provider.1=sun.security.provider.Sun".to_vec()),
    ]
}

fn tar_gz(files: &[(&str, Vec<u8>)]) -> Vec<u8> {
    let mut archive = tar::Builder::new(GzEncoder::new(Vec::new(), Compression::none()));
    let mut root = tar::Header::new_gnu();
    root.set_entry_type(tar::EntryType::Directory);
    root.set_mode(0o755);
    root.set_size(0);
    archive.append_data(&mut root, "zulu21-jre", std::io::empty()).unwrap();
    for (name, content) in files {
        let mut header = tar::Header::new_gnu();
        header.set_mode(0o755);
        header.set_size(content.len() as u64);
        archive.append_data(&mut header, format!("zulu21-jre/{name}"), content.as_slice()).unwrap();
    }
    archive.into_inner().unwrap().finish().unwrap()
}

fn zip(files: &[(&str, Vec<u8>)]) -> Vec<u8> {
    let mut archive = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Stored)
        .unix_permissions(0o755);
    for (name, content) in files {
        archive.start_file(format!("zulu21-jre/{name}"), options).unwrap();
        archive.write_all(content).unwrap();
    }
    archive.finish().unwrap().into_inner()
}

fn with_a_flipped_module_byte(mut archive: Vec<u8>) -> Vec<u8> {
    let position = archive.windows(400).position(|bytes| bytes == [7; 400]).unwrap();
    archive[position + 200] = 8;
    archive
}

fn flip_the_last_byte(path: &Path) {
    let mut content = std::fs::read(path).unwrap();
    *content.last_mut().unwrap() ^= 1;
    std::fs::write(path, content).unwrap();
}

fn cut_off(path: &Path) {
    let length = std::fs::metadata(path).unwrap().len();
    std::fs::File::options().write(true).open(path).unwrap().set_len(length - 1).unwrap();
}

#[tokio::test]
async fn both_archive_types_install_a_usable_java() {
    for (name, archive) in [("java.tar.gz", tar_gz(&java_21())), ("java.zip", zip(&java_21()))] {
        let java = Installation::empty();

        assert!(java.install(name, &archive).await, "{name}");

        assert_eq!(java.find().await, Some(java.file("bin/java")), "{name}");
        assert!(java.leftovers().is_empty(), "{name}");
    }
}

#[tokio::test]
async fn an_intact_java_of_an_older_launcher_is_kept() {
    let java_21 = Installation::installed_by_an_older_launcher(&java_21());
    let java_8 = Installation::installed_by_an_older_launcher(&java_8());

    assert_eq!(java_21.find().await, Some(java_21.file("bin/java")));
    assert_eq!(java_8.find().await, Some(java_8.file("bin/java")));
}

#[tokio::test]
async fn a_damaged_java_is_not_used_and_can_be_replaced() {
    let damages: [fn(&Installation); 5] = [
        |java| cut_off(&java.file(MODULES)),
        |java| std::fs::remove_file(java.file(JVM_CONFIG)).unwrap(),
        |java| std::fs::remove_file(java.file(SECURITY_CONFIG)).unwrap(),
        |java| std::fs::write(java.file(SECURITY_CONFIG), "").unwrap(),
        |java| std::fs::write(java.file(OLD_ARCHIVE), "unfinished extraction").unwrap(),
    ];
    for damage in damages {
        let java = Installation::installed_by_an_older_launcher(&java_21());
        damage(&java);
        assert_eq!(java.find().await, None);

        assert!(java.install("java.tar.gz", &tar_gz(&java_21())).await);

        assert_eq!(java.find().await, Some(java.file("bin/java")));
    }
}

#[tokio::test]
async fn classes_that_change_after_the_installation_are_noticed() {
    for (files, classes) in [(java_21(), MODULES), (java_8(), "lib/rt.jar")] {
        let java = Installation::empty();
        assert!(java.install("java.tar.gz", &tar_gz(&files)).await, "{classes}");
        flip_the_last_byte(&java.file(classes));

        assert_eq!(java.find().await, None, "{classes}");

        assert!(java.install("java.tar.gz", &tar_gz(&files)).await, "{classes}");
        assert_eq!(java.find().await, Some(java.file("bin/java")), "{classes}");
    }
}

#[tokio::test]
async fn classes_of_an_older_launcher_are_watched_from_the_first_start_on() {
    let java = Installation::installed_by_an_older_launcher(&java_21());
    assert!(java.find().await.is_some());
    assert!(java.find().await.is_some());

    flip_the_last_byte(&java.file(MODULES));

    assert_eq!(java.find().await, None);
}

#[tokio::test]
async fn a_checksum_lost_in_a_power_cut_does_not_make_java_unusable() {
    let java = Installation::installed_by_an_older_launcher(&java_21());
    assert!(java.find().await.is_some());

    std::fs::write(java.file(CHECKSUM_FILE), [0; 40]).unwrap();
    assert!(java.find().await.is_some());

    flip_the_last_byte(&java.file(MODULES));
    assert_eq!(java.find().await, None);
}

#[tokio::test]
async fn a_signed_macos_bundle_is_left_as_it_is() {
    let in_bundle: Vec<(String, Vec<u8>)> = java_21()
        .into_iter()
        .map(|(name, content)| (format!("Contents/Home/{name}"), content))
        .chain([("Contents/_CodeSignature/CodeResources".to_string(), b"sealed".to_vec())])
        .collect();
    let in_bundle: Vec<(&str, Vec<u8>)> = in_bundle.iter().map(|(name, content)| (name.as_str(), content.clone())).collect();
    let java = Installation::installed_by_an_older_launcher(&in_bundle);

    assert_eq!(java.find().await, Some(java.file("Contents/Home/bin/java")));
    assert!(!java.file("Contents/Home").join(CHECKSUM_FILE).exists());
}

#[tokio::test]
async fn a_cut_off_class_archive_of_java_8_is_noticed() {
    let java = Installation::installed_by_an_older_launcher(&java_8());
    std::fs::File::options().write(true).open(java.file("lib/rt.jar")).unwrap().set_len(40).unwrap();

    assert_eq!(java.find().await, None);
}

#[tokio::test]
async fn java_8_without_its_security_settings_is_noticed() {
    let java = Installation::installed_by_an_older_launcher(&java_8());
    std::fs::remove_file(java.file(JAVA_8_SECURITY_CONFIG)).unwrap();

    assert_eq!(java.find().await, None);
}

#[tokio::test]
async fn an_intact_java_can_be_installed_again() {
    let installation = Installation::installed_by_an_older_launcher(&java_21());

    installation.service.install_again_on_next_start(&installation.runtime).await.unwrap();
    assert!(installation.find().await.is_none());

    assert!(installation.install("java.tar.gz", &tar_gz(&java_21())).await);
    assert!(installation.find().await.is_some());
}

#[tokio::test]
async fn a_broken_archive_never_replaces_the_installed_java() {
    let tar_gz = tar_gz(&java_21());
    let zip = zip(&java_21());
    let broken = [
        ("java.tar.gz", tar_gz[..tar_gz.len() / 2].to_vec()),
        ("java.zip", zip[..zip.len() / 2].to_vec()),
        ("java.tar.gz", with_a_flipped_module_byte(tar_gz)),
        ("java.zip", with_a_flipped_module_byte(zip)),
    ];
    for (name, archive) in broken {
        let java = Installation::installed_by_an_older_launcher(&java_21());

        assert!(!java.install(name, &archive).await, "{name}");

        assert_eq!(java.find().await, Some(java.file("bin/java")), "{name}");
        assert!(java.leftovers().is_empty(), "{name}");
    }
}

#[tokio::test]
async fn a_java_that_cannot_be_moved_gets_a_replacement_next_to_it() {
    let java = Installation::installed_by_an_older_launcher(&java_21());
    cut_off(&java.file(MODULES));
    std::fs::write(java.base.path().join("zulu_21.old"), "blocks the rename").unwrap();

    assert!(java.install("java.tar.gz", &tar_gz(&java_21())).await);

    assert_eq!(java.find().await, Some(java.runtime.dirs[1].join("bin/java")));
}

async fn zulu_api(plain: StatusCode, javafx: StatusCode) -> String {
    let answer = move |Query(query): Query<HashMap<String, String>>| async move {
        match query.get("javafx").map(String::as_str) {
            Some("true") => (javafx, Json(serde_json::json!({ "url": "with-javafx" }))),
            _ => (plain, Json(serde_json::json!({ "url": "plain" }))),
        }
    };
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let app = Router::new().route("/latest/", get(answer));
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    format!("http://{address}/latest/?jdk_version=21")
}

#[tokio::test]
async fn the_downloaded_java_has_javafx_where_zulu_offers_it() {
    let api = zulu_api(StatusCode::OK, StatusCode::OK).await;
    assert_eq!(resolve_zulu_url(&api).await.unwrap(), "with-javafx");
}

#[tokio::test]
async fn systems_without_a_javafx_java_still_get_a_java() {
    let api = zulu_api(StatusCode::OK, StatusCode::NOT_FOUND).await;
    assert_eq!(resolve_zulu_url(&api).await.unwrap(), "plain");
}

#[tokio::test]
async fn an_outage_of_zulu_does_not_install_a_java_without_javafx() {
    let api = zulu_api(StatusCode::OK, StatusCode::SERVICE_UNAVAILABLE).await;
    assert!(resolve_zulu_url(&api).await.is_err());
}

#[tokio::test]
async fn a_java_zulu_does_not_have_is_an_error() {
    let api = zulu_api(StatusCode::NOT_FOUND, StatusCode::NOT_FOUND).await;
    assert!(resolve_zulu_url(&api).await.is_err());
}

const CPU_X86_64: u32 = 0x0100_0007;
const CPU_ARM64: u32 = 0x0100_000C;

fn mac_binary(cpu: u32) -> Vec<u8> {
    [0xFEED_FACF, cpu].iter().flat_map(|field| u32::to_le_bytes(*field)).collect()
}

fn universal_mac_binary(cpus: &[u32]) -> Vec<u8> {
    let mut file = Vec::new();
    for field in [0xCAFE_BABE, cpus.len() as u32] {
        file.extend(u32::to_be_bytes(field));
    }
    for cpu in cpus {
        file.extend(u32::to_be_bytes(*cpu));
        file.extend([0; 16]);
    }
    file
}

fn java_21_with(binary: Vec<u8>) -> Vec<(&'static str, Vec<u8>)> {
    let mut files = java_21();
    files[0].1 = binary;
    files
}

fn cpus_of_this_and_the_other_architecture() -> (u32, u32) {
    match ARCHITECTURE {
        Architecture::AARCH64 => (CPU_ARM64, CPU_X86_64),
        _ => (CPU_X86_64, CPU_ARM64),
    }
}

#[tokio::test]
async fn a_java_for_another_processor_is_replaced() {
    let (own, other) = cpus_of_this_and_the_other_architecture();
    let java = Installation::installed_by_an_older_launcher(&java_21_with(mac_binary(other)));
    let only_executable = std::fs::Permissions::from_mode(0o111);
    std::fs::set_permissions(java.file("bin/java"), only_executable).unwrap();

    assert_eq!(java.find().await, None);

    let archive = tar_gz(&java_21_with(mac_binary(own)));
    assert!(java.install("java.tar.gz", &archive).await);
    assert_eq!(java.find().await, Some(java.file("bin/java")));
    assert_eq!(std::fs::read(java.file("bin/java")).unwrap(), mac_binary(own));
}

#[tokio::test]
async fn a_java_for_this_processor_is_kept() {
    let (own, _) = cpus_of_this_and_the_other_architecture();
    for binary in [mac_binary(own), universal_mac_binary(&[CPU_X86_64, CPU_ARM64])] {
        let java = Installation::installed_by_an_older_launcher(&java_21_with(binary));

        assert_eq!(java.find().await, Some(java.file("bin/java")));
    }
}

#[test]
fn apple_silicon_uses_intel_java_only_before_minecraft_1_19() {
    let on_apple_silicon =
        |component| java_architecture(OperatingSystem::OSX, Architecture::AARCH64, Some(component));

    for component in ["jre-legacy", "java-runtime-alpha", "java-runtime-beta"] {
        assert_eq!(on_apple_silicon(component), Architecture::X64, "{component}");
    }
    for component in ["java-runtime-gamma", "java-runtime-delta", "java-runtime-epsilon"] {
        assert_eq!(on_apple_silicon(component), Architecture::AARCH64, "{component}");
    }
}

#[test]
fn other_computers_use_java_for_their_own_processor() {
    for (os, launcher) in [
        (OperatingSystem::OSX, Architecture::X64),
        (OperatingSystem::WINDOWS, Architecture::X64),
        (OperatingSystem::LINUX, Architecture::AARCH64),
    ] {
        assert_eq!(java_architecture(os, launcher, Some("jre-legacy")), launcher);
    }
}
