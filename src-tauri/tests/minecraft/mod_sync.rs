use noriskclient_launcher_v3_lib::minecraft::downloads::mod_resolver::TargetMod;
use noriskclient_launcher_v3_lib::minecraft::downloads::ModDownloadService;
use std::fs::{self, File};
use std::io::{Cursor, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};
use tempfile::TempDir;

const MOD_CONTENT: &[u8] = b"mod content";

struct Folders {
    root: TempDir,
    cached: PathBuf,
    copied: PathBuf,
}

fn jar() -> Vec<u8> {
    let mut jar = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let stored = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    jar.start_file("mod.txt", stored).unwrap();
    jar.write_all(MOD_CONTENT).unwrap();
    jar.finish().unwrap().into_inner()
}

fn with_damaged_content(jar: &[u8]) -> Vec<u8> {
    let mut damaged = jar.to_vec();
    let position = damaged.windows(MOD_CONTENT.len()).position(|part| part == MOD_CONTENT).unwrap();
    damaged[position] ^= 0x80;
    damaged
}

fn write(path: &Path, content: &[u8], written: SystemTime) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, content).unwrap();
    File::options().write(true).open(path).unwrap().set_modified(written).unwrap();
}

impl Folders {
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        let cached = root.path().join("mod_cache").join("mod.jar");
        let copied = root.path().join("mods").join("mod.jar");
        Self { root, cached, copied }
    }

    async fn sync(&self) {
        let target = TargetMod {
            filename: "mod.jar".into(),
            cache_path: self.cached.clone(),
            sha1: None,
        };
        ModDownloadService::with_concurrency(1)
            .sync_mods_to_profile(&[target], &self.root.path().join("mods"))
            .await
            .unwrap();
    }
}

#[tokio::test]
async fn a_mod_downloaded_again_replaces_its_older_copy_of_the_same_size() {
    let folders = Folders::new();
    let now = SystemTime::now();
    write(&folders.copied, &with_damaged_content(&jar()), now - Duration::from_secs(60));
    write(&folders.cached, &jar(), now);

    folders.sync().await;

    assert_eq!(fs::read(&folders.copied).unwrap(), jar());
}

#[tokio::test]
async fn a_copy_newer_than_the_cached_mod_is_kept() {
    let folders = Folders::new();
    let copied_at = SystemTime::now() - Duration::from_secs(60);
    write(&folders.cached, &jar(), copied_at - Duration::from_secs(60));
    write(&folders.copied, &jar(), copied_at);

    folders.sync().await;

    assert_eq!(fs::metadata(&folders.copied).unwrap().modified().unwrap(), copied_at);
}
