use async_zip::tokio::read::seek::ZipFileReader;
use async_zip::tokio::write::ZipFileWriter;
use async_zip::{Compression, ZipEntryBuilder};
use noriskclient_launcher_v3_lib::commands::profile_command::ExportProfileParams;
use noriskclient_launcher_v3_lib::integrations::mrpack::is_manifest_mod_path;
use noriskclient_launcher_v3_lib::state::profile_state::Mod;
use noriskclient_launcher_v3_lib::utils::export_utils::*;
use std::collections::HashSet;
use std::path::Path;
use tokio::fs;
use tokio::io::BufReader;

#[test]
fn only_a_selection_far_over_the_limit_stops_the_export_early() {
    assert!(!clearly_over_limit(150, Some(100)));
    assert!(!clearly_over_limit(200, Some(100)));
    assert!(clearly_over_limit(201, Some(100)));
    assert!(!clearly_over_limit(u64::MAX, None));
    assert!(!clearly_over_limit(u64::MAX, Some(0)));
}

#[tokio::test]
async fn trailing_manifest_is_found_by_name() {
    let dir = tempfile::tempdir().unwrap();
    let archive_path = dir.path().join("pack.noriskpack");

    let mut file = fs::File::create(&archive_path).await.unwrap();
    let mut writer = ZipFileWriter::with_tokio(&mut file);
    for name in ["overrides/config/a.txt", "overrides/mods/b.jar"] {
        writer
            .write_entry_whole(
                ZipEntryBuilder::new(name.to_string().into(), Compression::Deflate),
                b"payload",
            )
            .await
            .unwrap();
    }
    writer
        .write_entry_whole(
            ZipEntryBuilder::new("profile.json".to_string().into(), Compression::Deflate),
            br#"{"name":"trailing"}"#,
        )
        .await
        .unwrap();
    writer.close().await.unwrap();

    let opened = fs::File::open(&archive_path).await.unwrap();
    let mut reader = ZipFileReader::with_tokio(BufReader::new(opened))
        .await
        .unwrap();

    let index = reader
        .file()
        .entries()
        .iter()
        .position(|entry| {
            entry
                .filename()
                .as_str()
                .map_or(false, |name| name == "profile.json")
        })
        .expect("profile.json must be locatable even as the last entry");

    let mut buffer = Vec::new();
    reader
        .reader_with_entry(index)
        .await
        .unwrap()
        .read_to_end_checked(&mut buffer)
        .await
        .unwrap();
    assert_eq!(String::from_utf8(buffer).unwrap(), r#"{"name":"trailing"}"#);
}

#[tokio::test]
async fn no_selection_exports_no_files() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("options.txt"), "x")
        .await
        .unwrap();

    let selected = select_export_files(dir.path(), None, ExportMode::Normal).await.unwrap();
    assert!(selected.is_empty());
}

#[tokio::test]
async fn selection_covers_ticked_subtrees_only() {
    let dir = tempfile::tempdir().unwrap();
    let instance = dir.path();
    fs::create_dir_all(instance.join("config/sodium"))
        .await
        .unwrap();
    fs::create_dir_all(instance.join("logs")).await.unwrap();
    fs::write(instance.join("config/sodium/opts.json"), "{}")
        .await
        .unwrap();
    fs::write(instance.join("logs/latest.log"), "log")
        .await
        .unwrap();
    fs::write(instance.join("options.txt"), "opts")
        .await
        .unwrap();

    let include = vec![instance.join("config"), instance.join("options.txt")];
    let mut selected = select_export_files(instance, Some(&include), ExportMode::Normal)
        .await
        .unwrap()
        .iter()
        .filter_map(|path| relative_zip_path(instance, path))
        .collect::<Vec<_>>();
    selected.sort();

    assert_eq!(selected, vec!["config/sodium/opts.json", "options.txt"]);
}

#[tokio::test]
async fn a_support_export_of_mods_leaves_our_own_nrc_jars_at_home() {
    let dir = tempfile::tempdir().unwrap();
    let instance = dir.path();
    fs::create_dir_all(instance.join("mods/nrc-1.21.4-fabric")).await.unwrap();
    fs::write(instance.join("mods/mine.jar"), "x").await.unwrap();
    fs::write(instance.join("mods/off.jar.disabled"), "x").await.unwrap();
    fs::write(instance.join("mods/nrc-1.21.4-fabric/nrc-client.jar"), "x").await.unwrap();

    let include = &vec![instance.join("mods")];
    let pick = |mode| async move {
        let mut picked = select_export_files_sized(instance, Some(include), mode)
            .await
            .unwrap()
            .into_iter()
            .filter_map(|(path, _)| relative_zip_path(instance, &path))
            .collect::<Vec<_>>();
        picked.sort();
        picked
    };
    assert_eq!(pick(ExportMode::Support).await, vec!["mods/mine.jar", "mods/off.jar.disabled"]);
    assert!(pick(ExportMode::Normal).await.contains(&"mods/nrc-1.21.4-fabric/nrc-client.jar".to_string()));
}

#[cfg(unix)]
fn link_dir(target: &Path, link: &Path) -> std::io::Result<()> {
    std::os::unix::fs::symlink(target, link)
}

#[cfg(windows)]
fn link_dir(target: &Path, link: &Path) -> std::io::Result<()> {
    std::os::windows::fs::symlink_dir(target, link)
}

#[tokio::test]
async fn linked_in_content_is_still_collected() {
    let dir = tempfile::tempdir().unwrap();
    let instance = dir.path().join("instance");
    let shared = dir.path().join("shared");
    fs::create_dir_all(&instance).await.unwrap();
    fs::create_dir_all(&shared).await.unwrap();
    fs::write(shared.join("sodium.jar"), "jar").await.unwrap();
    fs::write(instance.join("options.txt"), "opts")
        .await
        .unwrap();

    if link_dir(&shared, &instance.join("mods")).is_err() {
        return;
    }

    let mut files = Vec::new();
    collect_all_files_recursive(&instance, &mut files, ExportMode::Normal)
        .await
        .unwrap();

    let mut collected: Vec<String> = files
        .iter()
        .filter_map(|path| relative_zip_path(&instance, path))
        .collect();
    collected.sort();
    assert_eq!(collected, vec!["mods/sodium.jar", "options.txt"]);
}

#[tokio::test]
async fn symlink_loop_terminates() {
    let dir = tempfile::tempdir().unwrap();
    let instance = dir.path().join("instance");
    fs::create_dir_all(instance.join("nested")).await.unwrap();
    fs::write(instance.join("nested/a.txt"), "a").await.unwrap();

    if link_dir(&instance, &instance.join("nested").join("loop")).is_err() {
        return;
    }

    let mut files = Vec::new();
    collect_all_files_recursive(&instance, &mut files, ExportMode::Normal)
        .await
        .unwrap();

    assert!(files.iter().any(|p| p.ends_with("a.txt")));
}

#[test]
fn loader_versions_lose_the_game_version_maven_prefix() {
    assert_eq!(
        normalize_loader_version("1.21.1-52.1.0", "1.21.1"),
        "52.1.0"
    );
    assert_eq!(
        normalize_loader_version("1.8.9-11.15.1.2318-1.8.9", "1.8.9"),
        "11.15.1.2318"
    );
    assert_eq!(
        normalize_loader_version("  1.20.1-47.4.20  ", "1.20.1"),
        "47.4.20"
    );
}

#[test]
fn loader_versions_lose_the_stable_annotation() {
    assert_eq!(
        normalize_loader_version("0.19.3 (stable)", "1.21.11"),
        "0.19.3"
    );
    assert_eq!(
        normalize_loader_version("0.17.0 (stable)", "1.20.1"),
        "0.17.0"
    );
}

#[test]
fn loader_versions_without_a_prefix_are_untouched() {
    assert_eq!(normalize_loader_version("52.1.0", "1.21.1"), "52.1.0");
    assert_eq!(normalize_loader_version("0.15.11", "1.21.1"), "0.15.11");
    assert_eq!(normalize_loader_version("21.1.203", "1.21.1"), "21.1.203");
    assert_eq!(normalize_loader_version("1.20.1", "1.20.1"), "1.20.1");
}

#[test]
fn relative_zip_path_normalises_separators_and_rejects_outsiders() {
    let base = Path::new("/instances/foo");
    assert_eq!(
        relative_zip_path(base, &base.join("config").join("a.json")).as_deref(),
        Some("config/a.json")
    );
    assert_eq!(
        relative_zip_path(base, Path::new("/instances/bar/a.json")),
        None
    );
}

#[test]
fn flattens_managed_mod_dirs_into_overrides_mods() {
    assert_eq!(
        override_zip_path("mods/nrc-1.21.1-fabric/sodium-0.6.jar").as_deref(),
        Some("overrides/mods/sodium-0.6.jar")
    );
    assert_eq!(
        override_zip_path("mods/nrc-1.21.1-neoforge-ab12/jei.jar").as_deref(),
        Some("overrides/mods/jei.jar")
    );
    assert_eq!(
        override_zip_path("custom_mods/my-mod.jar").as_deref(),
        Some("overrides/mods/my-mod.jar")
    );
}

#[test]
fn keeps_regular_paths_verbatim() {
    assert_eq!(
        override_zip_path("mods/local-mod.jar").as_deref(),
        Some("overrides/mods/local-mod.jar")
    );
    assert_eq!(
        override_zip_path("config/sodium-options.json").as_deref(),
        Some("overrides/config/sodium-options.json")
    );
    assert_eq!(
        override_zip_path("options.txt").as_deref(),
        Some("overrides/options.txt")
    );
    assert_eq!(
        override_zip_path("saves/world/level.dat").as_deref(),
        Some("overrides/saves/world/level.dat")
    );
}

#[test]
fn drops_launcher_internal_and_runtime_junk() {
    assert_eq!(override_zip_path("profile.json"), None);
    assert_eq!(override_zip_path("logs/latest.log"), None);
    assert_eq!(override_zip_path("crash-reports/crash-2026.txt"), None);
    assert_eq!(override_zip_path(".fabric/remappedJars/a.jar"), None);
    assert_eq!(override_zip_path(".mixin.out/class.json"), None);
    assert_eq!(override_zip_path("config/.DS_Store"), None);
}

#[test]
fn nested_mod_folders_still_resolve_to_the_bare_filename() {
    assert_eq!(
        override_zip_path("mods/1.21.1/sodium.jar").as_deref(),
        Some("overrides/mods/1.21.1/sodium.jar")
    );

    let zip_path = override_zip_path("mods/1.21.1/sodium.jar").unwrap();
    let rest = zip_path.strip_prefix(OVERRIDES_MODS_PREFIX).unwrap();
    assert_eq!(rest.rsplit('/').next().unwrap(), "sodium.jar");
}

#[tokio::test]
async fn a_support_export_skips_links_and_hidden_files() {
    let dir = tempfile::tempdir().unwrap();
    let instance = dir.path().join("instance");
    let shared = dir.path().join("shared");
    fs::create_dir_all(instance.join(".git")).await.unwrap();
    fs::create_dir_all(&shared).await.unwrap();
    fs::write(shared.join("secret.txt"), "s").await.unwrap();
    fs::write(instance.join(".git/config"), "c").await.unwrap();
    fs::write(instance.join(".hidden.json"), "{}").await.unwrap();
    fs::write(instance.join("options.txt"), "opts").await.unwrap();
    let linked = link_dir(&shared, &instance.join("linked")).is_ok();

    let mut files = Vec::new();
    collect_all_files_recursive(&instance, &mut files, ExportMode::Support)
        .await
        .unwrap();
    let collected: Vec<String> = files
        .iter()
        .filter_map(|path| relative_zip_path(&instance, path))
        .collect();
    assert_eq!(collected, vec!["options.txt"]);

    if linked {
        let mut normal = Vec::new();
        collect_all_files_recursive(&instance, &mut normal, ExportMode::Normal)
            .await
            .unwrap();
        assert!(normal.iter().any(|p| p.ends_with("secret.txt")));
    }
}

#[test]
fn only_text_files_are_masked() {
    assert!(is_text_file(Path::new("config/sodium.JSON")));
    assert!(is_text_file(Path::new("options.txt")));
    assert!(!is_text_file(Path::new("servers.dat")));
    assert!(!is_text_file(Path::new("mods/sodium.jar")));
}

#[test]
fn collecting_shows_files_done_and_only_the_file_name() {
    let step = ExportStep::collecting(3, 12, Some("overrides/config/sodium/options.json"));
    assert_eq!(step.phase, ExportPhase::Collecting);
    assert_eq!(step.file.as_deref(), Some("options.json"));
    assert_eq!(step.progress(), Some(0.25));
    assert_eq!(ExportStep::collecting(0, 0, None).progress(), None);
}

#[test]
fn uploading_reports_the_share_of_bytes_sent() {
    assert_eq!(ExportStep::uploading(512, 2048).progress(), Some(0.25));
    assert_eq!(ExportStep::uploading(4096, 2048).progress(), Some(1.0));
}

#[test]
fn checking_has_no_percent_so_the_bar_animates() {
    assert_eq!(ExportStep::checking().progress(), None);
}

#[test]
fn steps_travel_as_json_the_ui_can_read() {
    let json = serde_json::to_value(ExportStep::uploading(1, 2)).unwrap();
    assert_eq!(json, serde_json::json!({ "phase": "uploading", "done": 1, "total": 2, "file": null }));
}

fn exported_background(background: serde_json::Value) -> serde_json::Value {
    let profile: noriskclient_launcher_v3_lib::state::profile_state::Profile = serde_json::from_value(serde_json::json!({
        "id": "00000000-0000-0000-0000-000000000007",
        "name": "Survival",
        "path": "survival",
        "game_version": "1.21.11",
        "loader": "fabric",
        "settings": { "memory": { "min": 1024, "max": 4096 } },
        "background": background
    }))
    .unwrap();
    let exported = noriskclient_launcher_v3_lib::utils::profile_utils::sanitize_profile_for_export(&profile);
    serde_json::to_value(&exported).unwrap()["background"].clone()
}

#[test]
fn an_exported_pack_keeps_an_image_background_older_launchers_can_read() {
    let image = serde_json::json!({ "type": "image", "source": { "type": "url", "url": "https://example.com/bg.png" } });
    assert_eq!(exported_background(image.clone()), image);
}

#[test]
fn an_exported_pack_leaves_out_backgrounds_older_launchers_cannot_read() {
    for background in [
        serde_json::json!({ "type": "pattern", "id": 2 }),
        serde_json::json!({ "type": "block", "id": "diamond_block" }),
        serde_json::json!({ "type": "screenshot" }),
    ] {
        assert_eq!(exported_background(background), serde_json::Value::Null);
    }
}

#[test]
fn a_disabled_mod_is_exported_under_a_disabled_file_name() {
    let mod_named = |enabled: bool| {
        serde_json::from_value(serde_json::json!({
            "source": { "type": "local", "file_name": "sodium.jar" },
            "enabled": enabled
        }))
        .unwrap()
    };

    assert_eq!(mod_file_name(&mod_named(true)).as_deref(), Some("sodium.jar"));
    let disabled = mod_file_name(&mod_named(false)).unwrap();
    assert_eq!(disabled, "sodium.jar.disabled");
    assert!(is_manifest_mod_path(&format!("mods/{disabled}")));
}

fn profile_mod(display_name: Option<&str>, source: serde_json::Value) -> Mod {
    serde_json::from_value(serde_json::json!({
        "source": source,
        "enabled": true,
        "display_name": display_name,
    }))
    .unwrap()
}

fn gone_mod() -> MissingMod {
    MissingMod {
        name: "Gone Mod".to_string(),
        file_name: Some("gone.jar".to_string()),
    }
}

#[test]
fn every_mod_that_cannot_be_packed_is_named() {
    let mods = [
        profile_mod(Some("Sodium"), serde_json::json!({ "type": "local", "file_name": "sodium.jar" })),
        profile_mod(Some("Gone Mod"), serde_json::json!({ "type": "local", "file_name": "gone.jar" })),
        profile_mod(None, serde_json::json!({ "type": "maven", "coordinates": "a:b:1" })),
        profile_mod(None, serde_json::json!({ "type": "embedded", "name": "Loader API" })),
    ];

    let missing = missing_mods(&mods, &HashSet::from(["gone.jar".to_string()]));

    let without_file = MissingMod { name: "a:b:1".to_string(), file_name: None };
    assert_eq!(missing, [gone_mod(), without_file]);
}

async fn export_to(path: &Path, missing: Vec<MissingMod>, allow_missing: bool) -> PackExportOutcome {
    write_pack_unless_missing(path.to_path_buf(), missing, allow_missing, async {
        fs::write(path, "pack").await?;
        Ok(())
    })
    .await
    .unwrap()
}

#[tokio::test]
async fn no_pack_is_written_while_mods_are_missing() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("pack.mrpack");

    let outcome = export_to(&path, vec![gone_mod()], false).await;

    assert!(!path.exists());
    assert_eq!(
        serde_json::to_value(outcome).unwrap(),
        serde_json::json!({
            "status": "missing_mods",
            "missing_mods": [{ "name": "Gone Mod", "file_name": "gone.jar" }]
        })
    );
}

#[tokio::test]
async fn an_allowed_export_writes_the_pack_and_still_names_the_missing_mods() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("pack.mrpack");

    let outcome = export_to(&path, vec![gone_mod()], true).await;

    assert!(path.exists());
    assert_eq!(outcome, PackExportOutcome::Exported { path, missing_mods: vec![gone_mod()] });
}

#[tokio::test]
async fn a_complete_pack_needs_no_permission() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("pack.mrpack");

    let outcome = export_to(&path, Vec::new(), false).await;

    assert!(path.exists());
    assert_eq!(outcome, PackExportOutcome::Exported { path, missing_mods: Vec::new() });
}

#[test]
fn an_export_request_does_not_allow_missing_mods_by_default() {
    let params: ExportProfileParams = serde_json::from_value(serde_json::json!({
        "profile_id": "00000000-0000-0000-0000-000000000000",
        "file_name": "pack",
        "open_folder": false
    }))
    .unwrap();

    assert!(!params.allow_missing_mods);
}

#[test]
fn an_exported_pack_does_not_reveal_the_folders_opened_to_the_sandbox() {
    let profile: noriskclient_launcher_v3_lib::state::profile_state::Profile = serde_json::from_value(serde_json::json!({
        "name": "Survival",
        "path": "survival",
        "game_version": "1.21.11",
        "loader": "fabric",
        "settings": {
            "memory": { "min": 1024, "max": 4096 },
            "sandbox": { "mode": "always", "extra_paths": ["C:/Users/Max Mustermann/Videos"] }
        }
    }))
    .unwrap();
    let exported = noriskclient_launcher_v3_lib::utils::profile_utils::sanitize_profile_for_export(&profile);
    assert!(!serde_json::to_string(&exported).unwrap().contains("Mustermann"));
}
