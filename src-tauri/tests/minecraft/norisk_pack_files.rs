use axum::extract::{Path as UrlPath, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::Router;
use noriskclient_launcher_v3_lib::commands::blocked_mods_commands::{set_blocked_mods_config, BlockedModsConfig};
use noriskclient_launcher_v3_lib::error::{AppError, CommandError};
use noriskclient_launcher_v3_lib::integrations::norisk_packs::NoriskModpacksConfig;
use noriskclient_launcher_v3_lib::minecraft::downloads::accepted_missing_files::AcceptedMissingFiles;
use noriskclient_launcher_v3_lib::minecraft::downloads::mod_resolver::*;
use noriskclient_launcher_v3_lib::minecraft::downloads::NoriskPackDownloadService;
use noriskclient_launcher_v3_lib::state::profile_state::{ModLoader, NoriskModIdentifier, Profile};
use serde_json::json;
use std::collections::{HashMap, HashSet};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

const MODS: [&str; 2] = ["nrc-abstraction", "nrc-compat"];

fn jar_bytes(mod_id: &str) -> Vec<u8> {
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let same_time = zip::write::SimpleFileOptions::default().last_modified_time(zip::DateTime::default());
    zip.start_file("fabric.mod.json", same_time).unwrap();
    zip.write_all(json!({ "schemaVersion": 1, "id": mod_id, "version": "1" }).to_string().as_bytes()).unwrap();
    zip.finish().unwrap().into_inner()
}

fn cached(cache: &Path, mod_name: &str) -> PathBuf {
    let path = cache.join(format!("{mod_name}-1.jar"));
    std::fs::write(&path, jar_bytes(mod_name)).unwrap();
    path
}

fn pack_of(ids: &[&str], repository: &str) -> NoriskModpacksConfig {
    let mods: Vec<_> = ids
        .iter()
        .map(|id| {
            json!({
                "id": id,
                "displayName": id,
                "source": { "type": "maven", "repositoryRef": "nrc", "groupId": "gg.norisk", "artifactId": id },
                "compatibility": { "1.21.11": { "fabric": { "identifier": "1" } } }
            })
        })
        .collect();
    serde_json::from_value(json!({
        "packs": { "norisk-prod": { "displayName": "Prod", "description": "", "mods": mods } },
        "repositories": { "nrc": repository }
    }))
    .unwrap()
}

fn pack(repository: &str) -> NoriskModpacksConfig {
    pack_of(&MODS, repository)
}

fn profile() -> Profile {
    serde_json::from_value(json!({
        "name": "Test", "path": "test", "game_version": "1.21.11", "loader": "fabric",
        "selected_norisk_pack_id": "norisk-prod"
    }))
    .unwrap()
}

async fn missing(cache: &Path, profile: &Profile, own_mods: HashMap<String, TargetMod>, loose_jars: &[PathBuf]) -> Vec<String> {
    missing_of(&MODS, cache, profile, own_mods, loose_jars).await
}

async fn missing_of(
    ids: &[&str],
    cache: &Path,
    profile: &Profile,
    own_mods: HashMap<String, TargetMod>,
    loose_jars: &[PathBuf],
) -> Vec<String> {
    let mut final_mods = HashMap::new();
    let mut outcomes = HashMap::new();
    for entry in &pack_of(ids, "http://127.0.0.1:1").packs["norisk-prod"].mods {
        let outcome = resolve_pack_entry(
            entry,
            "norisk-prod",
            profile,
            "1.21.11",
            "fabric",
            &cache.to_path_buf(),
            &mut final_mods,
            true,
        )
        .await;
        outcomes.insert(entry.id.clone(), outcome);
    }
    final_mods.extend(own_mods);
    mark_replaced_pack_mods(&mut outcomes, &final_mods, loose_jars).await.unwrap();
    missing_pack_mods(&outcomes)
}

fn own_mod(key: &str, path: PathBuf) -> HashMap<String, TargetMod> {
    let filename = path.file_name().unwrap().to_string_lossy().into_owned();
    HashMap::from([(key.to_string(), TargetMod { filename, cache_path: path, sha1: None })])
}

#[tokio::test]
async fn a_full_cache_misses_nothing() {
    let cache = tempfile::tempdir().unwrap();
    for id in MODS {
        cached(cache.path(), id);
    }
    assert!(missing(cache.path(), &profile(), HashMap::new(), &[]).await.is_empty());
}

#[tokio::test]
async fn absent_and_half_written_pack_files_are_missing() {
    let cache = tempfile::tempdir().unwrap();
    let path = cached(cache.path(), "nrc-abstraction");
    let bytes = std::fs::read(&path).unwrap();
    std::fs::write(&path, &bytes[..bytes.len() / 2]).unwrap();
    assert_eq!(missing(cache.path(), &profile(), HashMap::new(), &[]).await, MODS);
}

#[tokio::test]
async fn a_switched_off_pack_mod_is_not_missing() {
    let cache = tempfile::tempdir().unwrap();
    cached(cache.path(), "nrc-abstraction");
    let mut profile = profile();
    profile.disabled_norisk_mods_detailed.insert(NoriskModIdentifier {
        pack_id: "norisk-prod".to_string(),
        mod_id: "nrc-compat".to_string(),
        game_version: "1.21.11".to_string(),
        loader: ModLoader::Fabric,
    });
    assert!(missing(cache.path(), &profile, HashMap::new(), &[]).await.is_empty());
}

#[tokio::test]
async fn a_blocked_pack_mod_is_not_missing() {
    let cache = tempfile::tempdir().unwrap();
    let ids = ["nrc-blocked"];
    assert_eq!(missing_of(&ids, cache.path(), &profile(), HashMap::new(), &[]).await, ids);

    set_blocked_mods_config(BlockedModsConfig {
        exact_filenames: vec!["nrc-blocked-1.jar".to_string()],
        ..Default::default()
    })
    .await
    .unwrap();
    assert!(missing_of(&ids, cache.path(), &profile(), HashMap::new(), &[]).await.is_empty());
}

#[tokio::test]
async fn an_own_version_of_the_same_project_replaces_the_pack_mod() {
    let cache = tempfile::tempdir().unwrap();
    cached(cache.path(), "nrc-abstraction");
    let own = cached(cache.path(), "my-build");
    let own = own_mod("maven:gg.norisk:nrc-compat", own);
    assert!(missing(cache.path(), &profile(), own, &[]).await.is_empty());
}

#[tokio::test]
async fn an_own_jar_with_the_same_mod_id_replaces_the_pack_mod() {
    let cache = tempfile::tempdir().unwrap();
    let own_folder = tempfile::tempdir().unwrap();
    cached(cache.path(), "nrc-abstraction");
    let jar = cached(own_folder.path(), "nrccompat");

    let listed = own_mod("local:nrccompat-1.jar", jar.clone());
    assert!(missing(cache.path(), &profile(), listed, &[]).await.is_empty());
    assert!(missing(cache.path(), &profile(), HashMap::new(), &[jar]).await.is_empty());
}

#[tokio::test]
async fn an_unrelated_own_mod_does_not_hide_a_missing_pack_mod() {
    let cache = tempfile::tempdir().unwrap();
    cached(cache.path(), "nrc-abstraction");
    let own = own_mod("local:zoom-1.jar", cached(cache.path(), "zoom"));
    assert_eq!(missing(cache.path(), &profile(), own, &[]).await, ["nrc-compat"]);
}

#[test]
fn the_player_is_told_which_files_are_missing_and_why() {
    let error = AppError::PackFilesMissing {
        mods: MODS.map(str::to_string).to_vec(),
        reason: "HTTP 503".to_string(),
    };
    let message: serde_json::Value = serde_json::from_str(&CommandError::from(error).event_message()).unwrap();
    assert_eq!(message["translatableKey"], "errors.pack_files_missing");
    assert_eq!(message["args"], json!(["nrc-abstraction, nrc-compat", "HTTP 503"]));
}

struct Maven {
    busy_answers: usize,
    compat_requests: AtomicUsize,
}

async fn answer(State(maven): State<Arc<Maven>>, UrlPath(path): UrlPath<String>) -> Response {
    let file = path.rsplit('/').next().unwrap();
    let Some(id) = file.strip_suffix("-1.jar") else {
        return StatusCode::NOT_FOUND.into_response();
    };
    if id == "nrc-compat" && maven.compat_requests.fetch_add(1, Ordering::SeqCst) < maven.busy_answers {
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    }
    jar_bytes(id).into_response()
}

async fn download_into(cache: &Path, busy_answers: usize) -> (bool, Vec<String>) {
    let (downloaded, _) = download_with(NoriskPackDownloadService::with_concurrency(5), cache, busy_answers).await;
    (downloaded, missing(cache, &profile(), HashMap::new(), &[]).await)
}

async fn download_with(service: NoriskPackDownloadService, cache: &Path, busy_answers: usize) -> (bool, usize) {
    let maven = Arc::new(Maven { busy_answers, compat_requests: AtomicUsize::new(0) });
    let app = Router::new().route("/*path", get(answer)).with_state(maven.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let repository = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

    let downloaded = service
        .download_pack_mods_to_cache(&pack(&repository), "norisk-prod", "1.21.11", "fabric", cache)
        .await;
    (downloaded.is_ok(), maven.compat_requests.load(Ordering::SeqCst))
}

async fn download_while_busy_for(busy_answers: usize) -> (bool, Vec<String>) {
    download_into(tempfile::tempdir().unwrap().path(), busy_answers).await
}

#[tokio::test]
async fn a_cut_off_pack_file_in_the_cache_is_loaded_again() {
    let cache = tempfile::tempdir().unwrap();
    let path = cached(cache.path(), "nrc-compat");
    let whole = std::fs::read(&path).unwrap();
    std::fs::write(&path, &whole[..whole.len() / 2]).unwrap();
    assert_eq!(download_into(cache.path(), 0).await, (true, Vec::new()));
    assert_eq!(std::fs::read(&path).unwrap(), whole);
}

#[tokio::test]
async fn a_maven_that_is_busy_for_a_moment_delivers_the_whole_pack() {
    assert_eq!(download_while_busy_for(2).await, (true, Vec::new()));
}

#[tokio::test]
async fn a_maven_that_stays_busy_leaves_only_its_file_missing() {
    assert_eq!(download_while_busy_for(usize::MAX).await, (false, vec!["nrc-compat".to_string()]));
}

#[tokio::test]
async fn offline_starts_work_with_a_full_cache() {
    let cache = tempfile::tempdir().unwrap();
    for id in MODS {
        cached(cache.path(), id);
    }
    NoriskPackDownloadService::with_concurrency(5)
        .download_pack_mods_to_cache(&pack("http://127.0.0.1:1"), "norisk-prod", "1.21.11", "fabric", cache.path())
        .await
        .unwrap();
}

#[tokio::test]
async fn a_file_the_player_does_without_costs_one_attempt_and_is_used_once_it_is_back() {
    let cache = tempfile::tempdir().unwrap();
    let service = || {
        let accepted = HashSet::from(["nrc-compat".to_string()]);
        NoriskPackDownloadService::with_concurrency(5).with_single_attempt_for(accepted)
    };
    assert_eq!(download_with(service(), cache.path(), usize::MAX).await, (false, 1));
    assert_eq!(download_with(service(), cache.path(), 0).await, (true, 1));
    assert!(missing(cache.path(), &profile(), HashMap::new(), &[]).await.is_empty());
}

#[test]
fn starting_anyway_is_remembered_per_profile() {
    let (profile, other) = (uuid::Uuid::new_v4(), uuid::Uuid::new_v4());
    let accepted = AcceptedMissingFiles::default();
    accepted.accept(profile, vec!["nrc-compat".to_string()]);
    accepted.accept(profile, vec!["nrc-owolib".to_string()]);

    assert_eq!(accepted.of(profile), HashSet::from(["nrc-compat".to_string(), "nrc-owolib".to_string()]));
    assert!(accepted.of(other).is_empty());
}
