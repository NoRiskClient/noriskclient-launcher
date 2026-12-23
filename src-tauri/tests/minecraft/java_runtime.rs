#![cfg(target_os = "linux")]

use flate2::{write::GzEncoder, Compression};
use noriskclient_launcher_v3_lib::minecraft::downloads::java_download::JavaDownloadService;
use noriskclient_launcher_v3_lib::minecraft::downloads::java_runtime_files::{
    check_runtime_files, RuntimeFiles,
};
use noriskclient_launcher_v3_lib::minecraft::dto::JavaDistribution;
use std::path::{Path, PathBuf};

const JAVA_VERSION: u32 = 21;
const MODULES: &str = "lib/modules";
const JVM_CONFIG: &str = "lib/jvm.cfg";

struct Installation {
    base: tempfile::TempDir,
    service: JavaDownloadService,
}

impl Installation {
    fn empty() -> Self {
        let base = tempfile::tempdir().unwrap();
        let service = JavaDownloadService::with_path(base.path().to_path_buf());
        Self { base, service }
    }

    async fn installed() -> Self {
        let installation = Self::empty();
        installation.install().await;
        installation
    }

    async fn install(&self) {
        let archive = self.base.path().join("java.tar.gz");
        write_archive(&archive);
        self.service.install_archive(&archive, &self.runtime_dir()).await.unwrap();
    }

    fn runtime_dir(&self) -> PathBuf {
        self.base.path().join("zulu_21")
    }

    fn file(&self, relative: &str) -> PathBuf {
        self.runtime_dir().join(relative)
    }

    async fn state(&self) -> RuntimeFiles {
        check_runtime_files(&self.runtime_dir()).await
    }
}

fn write_archive(path: &Path) {
    let file = std::fs::File::create(path).unwrap();
    let mut archive = tar::Builder::new(GzEncoder::new(file, Compression::fast()));
    let mut root = tar::Header::new_gnu();
    root.set_entry_type(tar::EntryType::Directory);
    root.set_mode(0o755);
    root.set_size(0);
    archive.append_data(&mut root, "zulu21-jre", std::io::empty()).unwrap();
    for (name, content) in [("bin/java", "binary"), (MODULES, "all modules"), (JVM_CONFIG, "-server KNOWN")] {
        let mut header = tar::Header::new_gnu();
        header.set_mode(0o755);
        header.set_size(content.len() as u64);
        archive.append_data(&mut header, format!("zulu21-jre/{name}"), content.as_bytes()).unwrap();
    }
    archive.into_inner().unwrap().finish().unwrap();
}

#[tokio::test]
async fn an_intact_java_is_reused() {
    let java = Installation::installed().await;

    let binary = java
        .service
        .get_or_download_java(JAVA_VERSION, &JavaDistribution::Zulu, None)
        .await
        .unwrap();

    assert_eq!(binary, java.file("bin/java"));
    assert_eq!(java.state().await, RuntimeFiles::Intact);
}

#[tokio::test]
async fn a_truncated_or_missing_file_is_noticed_and_repaired() {
    let java = Installation::installed().await;

    std::fs::write(java.file(MODULES), "all").unwrap();
    assert_eq!(java.state().await, RuntimeFiles::Damaged);
    java.install().await;
    assert_eq!(java.state().await, RuntimeFiles::Intact);

    std::fs::remove_file(java.file(JVM_CONFIG)).unwrap();
    assert_eq!(java.state().await, RuntimeFiles::Damaged);
    java.install().await;
    assert_eq!(java.state().await, RuntimeFiles::Intact);
}

#[tokio::test]
async fn a_java_without_a_file_list_is_not_trusted() {
    let java = Installation::empty();
    std::fs::create_dir_all(java.file("bin")).unwrap();
    std::fs::write(java.file("bin/java"), "binary").unwrap();
    std::fs::write(java.file("leftover"), "old").unwrap();
    assert_eq!(java.state().await, RuntimeFiles::Unknown);

    java.install().await;

    assert_eq!(java.state().await, RuntimeFiles::Intact);
    assert!(!java.file("leftover").exists());
}

#[tokio::test]
async fn a_broken_archive_keeps_the_previous_java() {
    let java = Installation::installed().await;
    let archive = java.base.path().join("broken.tar.gz");
    std::fs::write(&archive, "not an archive").unwrap();

    let result = java.service.install_archive(&archive, &java.runtime_dir()).await;

    assert!(result.is_err());
    assert_eq!(java.state().await, RuntimeFiles::Intact);
}
