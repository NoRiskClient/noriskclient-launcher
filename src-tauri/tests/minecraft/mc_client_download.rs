use axum::routing::get;
use axum::Router;
use noriskclient_launcher_v3_lib::minecraft::downloads::mc_client_download::MinecraftClientDownloadService;
use noriskclient_launcher_v3_lib::minecraft::dto::piston_meta::DownloadInfo;
use noriskclient_launcher_v3_lib::utils::hash_utils::calculate_sha1_from_bytes;
use std::io::{Cursor, Write};
use std::path::{Path, PathBuf};
use tokio::fs;

const VERSION: &str = "26.1.2";
const UNREACHABLE_URL: &str = "http://127.0.0.1:1/client.jar";
const CLASS_CONTENT: &[u8] = b"class bytes";

fn client_jar() -> Vec<u8> {
    let mut jar = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let stored = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    jar.start_file("net/minecraft/client/Minecraft.class", stored).unwrap();
    jar.write_all(CLASS_CONTENT).unwrap();
    jar.finish().unwrap().into_inner()
}

fn with_damaged_class(jar: &[u8]) -> Vec<u8> {
    let mut damaged = jar.to_vec();
    let position = damaged.windows(CLASS_CONTENT.len()).position(|part| part == CLASS_CONTENT).unwrap();
    damaged[position] ^= 0x80;
    damaged
}

fn download_info(jar: &[u8], url: String) -> DownloadInfo {
    DownloadInfo {
        path: None,
        sha1: calculate_sha1_from_bytes(jar),
        size: jar.len() as i64,
        url,
    }
}

async fn installed_jar(versions: &Path, content: &[u8]) -> PathBuf {
    let jar = versions.join(VERSION).join(format!("{VERSION}.jar"));
    fs::create_dir_all(jar.parent().unwrap()).await.unwrap();
    fs::write(&jar, content).await.unwrap();
    jar
}

async fn serve(jar: Vec<u8>) -> String {
    let app = Router::new().route("/client.jar", get(move || async move { jar }));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/client.jar", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    url
}

#[tokio::test]
async fn a_damaged_client_jar_of_the_right_size_is_downloaded_again() {
    let dir = tempfile::tempdir().unwrap();
    let intact = client_jar();
    let installed = installed_jar(dir.path(), &with_damaged_class(&intact)).await;
    let info = download_info(&intact, serve(intact.clone()).await);

    MinecraftClientDownloadService::with_path(dir.path().to_path_buf())
        .download_client(&info, VERSION)
        .await
        .unwrap();

    assert_eq!(fs::read(&installed).await.unwrap(), intact);
}

#[tokio::test]
async fn an_intact_client_jar_needs_no_network() {
    let dir = tempfile::tempdir().unwrap();
    let intact = client_jar();
    installed_jar(dir.path(), &intact).await;
    let info = download_info(&intact, UNREACHABLE_URL.to_string());

    MinecraftClientDownloadService::with_path(dir.path().to_path_buf())
        .download_client(&info, VERSION)
        .await
        .unwrap();
}
