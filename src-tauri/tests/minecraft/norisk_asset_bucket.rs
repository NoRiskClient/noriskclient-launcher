use axum::extract::{Path as UrlPath, RawQuery, State};
use axum::http::StatusCode;
use axum::routing::get;
use axum::Router;
use noriskclient_launcher_v3_lib::minecraft::downloads::norisk_asset_bucket::*;
use noriskclient_launcher_v3_lib::minecraft::downloads::norisk_assets_download::install_overrides;
use noriskclient_launcher_v3_lib::minecraft::dto::norisk_meta::NoriskAssets;
use noriskclient_launcher_v3_lib::minecraft::launch::launch_summary::DownloadStats;
use noriskclient_launcher_v3_lib::utils::hash_utils::calculate_md5_from_bytes;
use serde_json::json;
use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

const BUCKET: &str = "norisk-prod";

#[derive(Clone)]
struct Cdn {
    files: Arc<HashMap<String, Vec<u8>>>,
    cached: Arc<HashMap<String, Vec<u8>>>,
    hits: Arc<AtomicUsize>,
}

async fn serve_file(
    State(cdn): State<Cdn>,
    UrlPath(path): UrlPath<String>,
    RawQuery(version): RawQuery,
) -> Result<Vec<u8>, StatusCode> {
    cdn.hits.fetch_add(1, Ordering::SeqCst);
    let cached = version.and_then(|_| cdn.cached.get(&path));
    cached.or_else(|| cdn.files.get(&path)).cloned().ok_or(StatusCode::NOT_FOUND)
}

struct Fixture {
    dir: tempfile::TempDir,
    bucket: NoriskAssetBucket,
    hits: Arc<AtomicUsize>,
}

impl Fixture {
    async fn serving(files: &[(&str, &str)]) -> Self {
        Self::serving_with_cache(files, &[]).await
    }

    async fn serving_with_cache(files: &[(&str, &str)], cached: &[(&str, &str)]) -> Self {
        let cdn = Cdn {
            files: Arc::new(by_url_path(files)),
            cached: Arc::new(by_url_path(cached)),
            hits: Arc::default(),
        };
        let hits = cdn.hits.clone();
        let app = Router::new().route("/*path", get(serve_file)).with_state(cdn);
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

        let dir = tempfile::tempdir().unwrap();
        let bucket = NoriskAssetBucket::at(BUCKET, dir.path().join("store"), &url);
        Self { dir, bucket, hits }
    }

    async fn sync(&self, assets: &NoriskAssets) -> DownloadReport {
        let missing = self.bucket.missing(assets).await;
        self.bucket.download(missing, 1, None, || async { false }).await
    }

    fn stored(&self, body: &str) -> Option<String> {
        fs::read_to_string(self.bucket.object_path(&md5(body))).ok()
    }

    fn write_game_index(&self, assets: &NoriskAssets) {
        write(
            &self.dir.path().join(format!("store/indexes/{BUCKET}.json")),
            &serde_json::to_string(assets).unwrap(),
        );
    }
}

fn by_url_path(files: &[(&str, &str)]) -> HashMap<String, Vec<u8>> {
    files
        .iter()
        .map(|(name, body)| (format!("{BUCKET}/assets/{name}"), body.as_bytes().to_vec()))
        .collect()
}

fn md5(body: &str) -> String {
    calculate_md5_from_bytes(body.as_bytes())
}

fn write(path: &Path, body: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, body).unwrap();
}

fn index(files: &[(&str, &str)]) -> NoriskAssets {
    let objects: serde_json::Map<_, _> = files
        .iter()
        .map(|(name, body)| (name.to_string(), json!({ "hash": md5(body), "size": body.len() })))
        .collect();
    serde_json::from_value(json!({ "objects": objects })).unwrap()
}

#[tokio::test]
async fn only_new_files_are_downloaded_on_the_next_sync() {
    let files = [("a.png", "cape"), ("b.png", "hat")];
    let fixture = Fixture::serving(&files).await;

    assert_eq!(fixture.sync(&index(&files[..1])).await.downloaded, 1);
    let second = fixture.sync(&index(&files)).await;

    assert_eq!(second.downloaded, 1);
    assert_eq!(fixture.hits.load(Ordering::SeqCst), 2);
    assert_eq!(fixture.stored("cape").as_deref(), Some("cape"));
    assert_eq!(fixture.stored("hat").as_deref(), Some("hat"));
}

#[tokio::test]
async fn files_with_the_same_content_are_downloaded_once() {
    let files = [("a.png", "same"), ("b.png", "same"), ("c.png", "same")];
    let fixture = Fixture::serving(&files).await;

    fixture.sync(&index(&files)).await;

    assert_eq!(fixture.hits.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn a_file_another_bucket_already_has_is_not_downloaded() {
    let files = [("a.png", "cape"), ("b.png", "hat")];
    let fixture = Fixture::serving(&files).await;
    let other = NoriskAssetBucket::at("norisk-dev", fixture.dir.path().join("store"), "");
    write(&other.object_path(&md5("cape")), "cape");
    write(&other.object_path(&md5("hat")), "bad");

    let report = fixture.sync(&index(&files)).await;

    assert_eq!((report.reused, report.downloaded), (1, 1));
    assert_eq!(fixture.stored("cape").as_deref(), Some("cape"));
    assert_eq!(fixture.stored("hat").as_deref(), Some("hat"));
}

#[tokio::test]
async fn a_half_written_file_is_downloaded_again() {
    let files = [("a.png", "complete")];
    let fixture = Fixture::serving(&files).await;
    write(&fixture.bucket.object_path(&md5("complete")), "comp");

    fixture.sync(&index(&files)).await;

    assert_eq!(fixture.stored("complete").as_deref(), Some("complete"));
}

#[tokio::test]
async fn a_file_with_the_wrong_content_is_not_stored() {
    let fixture = Fixture::serving(&[("a.png", "evil"), ("b.png", "hat")]).await;

    let report = fixture.sync(&index(&[("a.png", "good"), ("b.png", "hat")])).await;

    assert_eq!((report.downloaded, report.failed), (1, 1));
    assert!(!report.is_complete());
    assert_eq!(fixture.stored("good"), None);
}

#[tokio::test]
async fn an_outdated_file_in_the_cdn_cache_is_loaded_past_the_cache() {
    let files = [("en_us.json", "new"), ("b.png", "hat")];
    let fixture = Fixture::serving_with_cache(&files, &[("en_us.json", "old")]).await;

    let report = fixture.sync(&index(&files)).await;

    assert!(report.is_complete());
    assert_eq!(fixture.stored("new").as_deref(), Some("new"));
    assert_eq!(fixture.stored("old"), None);
    assert_eq!(fixture.hits.load(Ordering::SeqCst), 3);
}

#[tokio::test]
async fn a_download_stops_when_asked_and_resumes_with_the_rest() {
    let files = [("a.png", "1"), ("b.png", "2"), ("c.png", "3")];
    let fixture = Fixture::serving(&files).await;
    let assets = index(&files);

    let missing = fixture.bucket.missing(&assets).await;
    let report = fixture.bucket.download(missing, 1, None, || async { true }).await;

    assert_eq!(report.downloaded, 1);
    assert!(report.interrupted);
    assert_eq!(fixture.bucket.missing(&assets).await.len(), 2);
    assert!(fixture.sync(&assets).await.is_complete());
    assert!(fixture.bucket.missing(&assets).await.is_empty());
}

#[tokio::test]
async fn an_unreachable_cdn_ends_the_download_early() {
    let fixture = Fixture::serving(&[]).await;
    let names: Vec<String> = (0..200).map(|i| format!("{i}.png")).collect();
    let files: Vec<(&str, &str)> = names.iter().map(|n| (n.as_str(), n.as_str())).collect();

    let report = fixture.sync(&index(&files)).await;

    assert!(report.interrupted);
    assert!(fixture.hits.load(Ordering::SeqCst) < 200);
}

#[tokio::test]
async fn cleanup_removes_only_files_nobody_references() {
    let files = [("a.png", "new"), ("b.png", "in game"), ("c.png", "old")];
    let fixture = Fixture::serving(&files).await;
    fixture.sync(&index(&files)).await;
    let foreign = fixture.dir.path().join("store").join(BUCKET).join("objects/notes.txt");
    write(&foreign, "keep");
    fixture.bucket.store_manifest(false, &index(&files[..1])).await.unwrap();
    fixture.write_game_index(&index(&files[1..2]));

    assert_eq!(fixture.bucket.remove_unreferenced().await.unwrap(), 1);

    assert!(fixture.stored("new").is_some());
    assert!(fixture.stored("in game").is_some());
    assert!(fixture.stored("old").is_none());
    assert!(foreign.exists());
}

#[tokio::test]
async fn cleanup_touches_nothing_without_a_readable_index() {
    let files = [("a.png", "cape")];
    let fixture = Fixture::serving(&files).await;
    fixture.sync(&index(&files)).await;

    assert_eq!(fixture.bucket.remove_unreferenced().await.unwrap(), 0);

    fixture.bucket.store_manifest(false, &index(&[("b.png", "hat")])).await.unwrap();
    write(&fixture.dir.path().join(format!("store/indexes/{BUCKET}.json")), "{ broken");
    assert_eq!(fixture.bucket.remove_unreferenced().await.unwrap(), 0);

    assert!(fixture.stored("cape").is_some());
}

#[tokio::test]
async fn overrides_reach_the_game_folder_without_replacing_player_files() {
    let files = [("overrides/config/a.json", "default a"), ("overrides/options.txt", "default options")];
    let fixture = Fixture::serving(&files).await;
    let game = fixture.dir.path().join("game");
    write(&game.join("options.txt"), "player options");

    install_overrides(&fixture.bucket, &index(&files), &game, 4, &DownloadStats::default())
        .await
        .unwrap();

    assert_eq!(fs::read_to_string(game.join("config/a.json")).unwrap(), "default a");
    assert_eq!(fs::read_to_string(game.join("options.txt")).unwrap(), "player options");
}
