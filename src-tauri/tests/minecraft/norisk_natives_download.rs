use noriskclient_launcher_v3_lib::minecraft::downloads::norisk_natives_download::*;

const SUPPORTED: [&str; 5] = ["windows-x86_64", "linux-x86_64", "linux-arm64", "macosx-x86_64", "macosx-arm64"];

#[test]
fn every_supported_platform_downloads_against_a_pinned_checksum() {
    for artifact in FFMPEG.artifacts {
        for platform in SUPPORTED {
            let pinned = artifact.sha256.iter().find(|(p, _)| *p == platform).map(|(_, sha)| *sha);
            let sha = pinned.unwrap_or_else(|| panic!("{} has no checksum for {}", artifact.artifact_id, platform));
            assert!(sha.len() == 64 && sha.bytes().all(|b| b.is_ascii_hexdigit()));
        }
    }
}

#[test]
fn a_version_bump_installs_into_a_new_folder() {
    const BUMPED: NativeBundle = NativeBundle {
        id: "nrc-ffmpeg",
        repository: "https://repo1.maven.org/maven2",
        notice: "",
        artifacts: &[NativeArtifact { group_id: "org.bytedeco", artifact_id: "ffmpeg", version: "9.0-1.5.15", sha256: &[] }],
    };
    let current = NoriskNativesDownloadService::install_dir(&FFMPEG, "windows-x86_64");
    let bumped = NoriskNativesDownloadService::install_dir(&BUMPED, "windows-x86_64");
    assert_ne!(current, bumped);
    assert_eq!(current.parent(), bumped.parent());
}
