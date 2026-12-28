use std::ffi::OsString;
use std::path::PathBuf;

use noriskclient_launcher_v3_lib::minecraft::launch::sandbox::{
    add_mods_lists, granted_paths, is_known_source, should_sandbox, split_command,
    swap_access_token, GrantedPaths, SandboxMode, SandboxOverrides, SandboxSettings,
};
use noriskclient_launcher_v3_lib::minecraft::launch::sandbox_runtime;
use noriskclient_launcher_v3_lib::state::profile_state::ModSource;

fn args(list: &[&str]) -> Vec<OsString> {
    list.iter().map(OsString::from).collect()
}

#[test]
fn the_sandbox_is_off_unless_someone_turns_it_on() {
    let defaults = SandboxSettings::default();
    assert_eq!(defaults.mode, SandboxMode::Never);
    assert_eq!(SandboxOverrides::default().apply(&defaults), defaults);
}

#[test]
fn like_modrinth_network_and_downloads_are_allowed_and_documents_are_not() {
    let defaults = SandboxSettings::default();
    assert!(defaults.allow_network);
    assert!(defaults.allow_downloads);
    assert!(!defaults.allow_documents);
    assert!(defaults.extra_paths.is_empty());
}

#[test]
fn a_profile_overrides_only_what_it_sets() {
    let global = SandboxSettings { mode: SandboxMode::Always, extra_paths: vec!["/shared".into()], ..Default::default() };
    let profile = SandboxOverrides { mode: Some(SandboxMode::Never), allow_network: Some(false), ..Default::default() };
    let applied = profile.apply(&global);
    assert_eq!(applied.mode, SandboxMode::Never);
    assert!(!applied.allow_network);
    assert!(applied.allow_downloads);
    assert_eq!(applied.extra_paths, vec!["/shared".to_string()]);
}

#[test]
fn old_or_partial_settings_files_still_load() {
    let settings: SandboxSettings = serde_json::from_str(r#"{"mode":"unknown_mods"}"#).unwrap();
    assert_eq!(settings.mode, SandboxMode::UnknownMods);
    assert!(settings.allow_network);
    let overrides: SandboxOverrides = serde_json::from_str("{}").unwrap();
    assert_eq!(overrides, SandboxOverrides::default());
}

#[test]
fn downloads_and_documents_are_only_shared_read_only_when_allowed() {
    let settings = SandboxSettings { allow_downloads: true, allow_documents: false, ..Default::default() };
    let granted = granted_paths(&settings, Some("/dl".into()), Some("/docs".into()));
    assert_eq!(granted, GrantedPaths { read_only: vec![PathBuf::from("/dl")], read_write: vec![] });
}

#[test]
fn extra_folders_are_shared_writable_and_blank_entries_are_ignored() {
    let settings = SandboxSettings {
        allow_downloads: false,
        extra_paths: vec![" /worlds ".into(), "  ".into()],
        ..Default::default()
    };
    let granted = granted_paths(&settings, Some("/dl".into()), None);
    assert!(granted.read_only.is_empty());
    assert_eq!(granted.read_write, vec![PathBuf::from("/worlds")]);
}

#[test]
fn the_mode_is_stored_in_snake_case() {
    assert_eq!(serde_json::to_string(&SandboxMode::UnknownMods).unwrap(), "\"unknown_mods\"");
    let parsed: SandboxMode = serde_json::from_str("\"always\"").unwrap();
    assert_eq!(parsed, SandboxMode::Always);
}

#[test]
fn unknown_mods_mode_only_sandboxes_profiles_with_unknown_mods() {
    assert!(!should_sandbox(SandboxMode::Never, true));
    assert!(should_sandbox(SandboxMode::Always, false));
    assert!(should_sandbox(SandboxMode::UnknownMods, true));
    assert!(!should_sandbox(SandboxMode::UnknownMods, false));
}

#[test]
fn mods_from_reviewed_platforms_are_known() {
    assert!(is_known_source(&ModSource::Modrinth {
        project_id: "AANobbMI".into(),
        version_id: "v".into(),
        file_name: "sodium.jar".into(),
        download_url: "https://cdn.modrinth.com/x".into(),
        file_hash_sha1: None,
    }));
    assert!(is_known_source(&ModSource::CurseForge {
        project_id: "1".into(),
        file_id: "2".into(),
        file_name: "jei.jar".into(),
        download_url: "https://edge.forgecdn.net/x".into(),
        file_hash_sha1: None,
        file_fingerprint: None,
    }));
    assert!(is_known_source(&ModSource::Embedded { name: "Fabric API".into() }));
}

#[test]
fn local_files_and_links_are_unknown() {
    assert!(!is_known_source(&ModSource::Local { file_name: "x.jar".into() }));
    assert!(!is_known_source(&ModSource::Url { url: "https://example.com/x.jar".into(), file_name: None }));
    assert!(!is_known_source(&ModSource::Maven { coordinates: "a:b:1".into(), repository_url: None }));
}

#[test]
fn the_command_is_split_around_the_main_class() {
    let classpath = std::env::join_paths([PathBuf::from("a.jar"), PathBuf::from("b.jar")]).unwrap();
    let mut list = args(&["-Xmx2G", "-cp"]);
    list.push(classpath);
    list.extend(args(&[
        "-Djava.library.path=/natives",
        "-Dnorisk.pack=prod",
        "net.fabricmc.loader.impl.launch.knot.KnotClient",
        "--username",
        "Steve",
    ]));

    let split = split_command(&list, "net.fabricmc.loader.impl.launch.knot.KnotClient").unwrap();

    assert_eq!(split.jvm_args, args(&["-Xmx2G", "-Dnorisk.pack=prod"]));
    assert_eq!(split.classpath, vec![PathBuf::from("a.jar"), PathBuf::from("b.jar")]);
    assert_eq!(split.main_class, OsString::from("net.fabricmc.loader.impl.launch.knot.KnotClient"));
    assert_eq!(split.game_args, args(&["--username", "Steve"]));
}

#[test]
fn paths_the_sandbox_sets_itself_are_left_out() {
    let list = args(&[
        "-Djna.tmpdir=/natives",
        "-Dorg.lwjgl.system.SharedLibraryExtractPath=/natives",
        "-Dio.netty.native.workdir=/natives",
        "-Duser.home=/home",
        "-Dlog4j.configurationFile=/meta/log.xml",
        "-Djna.tmpdir.extra=kept",
        "Main",
    ]);
    let split = split_command(&list, "Main").unwrap();
    assert_eq!(split.jvm_args, args(&["-Dlog4j.configurationFile=/meta/log.xml", "-Djna.tmpdir.extra=kept"]));
}

#[test]
fn the_long_classpath_flag_is_understood_too() {
    let list = args(&["-classpath", "only.jar", "Main"]);
    let split = split_command(&list, "Main").unwrap();
    assert_eq!(split.classpath, vec![PathBuf::from("only.jar")]);
    assert!(split.jvm_args.is_empty());
}

#[test]
fn a_command_without_its_main_class_cannot_be_split() {
    assert!(split_command(&args(&["-Xmx2G", "-cp", "a.jar"]), "Main").is_none());
}

#[test]
fn the_real_access_token_never_reaches_the_game() {
    let mut game = args(&["--username", "Steve", "--accessToken", "real-secret", "--version", "1.21"]);
    swap_access_token(&mut game, "SandboxAccessToken_x");
    assert_eq!(
        game,
        args(&["--username", "Steve", "--accessToken", "SandboxAccessToken_x", "--version", "1.21"])
    );
}

#[test]
fn the_real_access_token_never_reaches_old_versions_either() {
    let mut game = args(&["Steve", "token:real-secret:0123abcd", "--gameDir", "/game"]);
    swap_access_token(&mut game, "SandboxAccessToken_x");
    assert_eq!(
        game,
        args(&["Steve", "token:SandboxAccessToken_x:0123abcd", "--gameDir", "/game"])
    );
}

#[test]
fn mod_lists_passed_by_file_are_found() {
    let jvm = args(&[
        "-Dfabric.addMods=@/meta/runtime/fabric-mods.txt",
        "-Dnrc.addMods=@/meta/runtime/forge-mods.txt",
        "-Dfabric.modsFolder=/instance/mods",
        "-Dother=@notalist",
    ]);
    assert_eq!(
        add_mods_lists(&jvm),
        vec![
            PathBuf::from("/meta/runtime/fabric-mods.txt"),
            PathBuf::from("/meta/runtime/forge-mods.txt"),
        ]
    );
}

#[test]
fn sandbox_api_starts_before_anything_set_up_tls() {
    assert!(std::panic::catch_unwind(sandbox_runtime::api_service).is_ok());
}
