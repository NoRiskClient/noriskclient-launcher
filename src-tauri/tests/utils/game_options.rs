use noriskclient_launcher_v3_lib::error::CommandError;
use noriskclient_launcher_v3_lib::utils::game_options::{
    apply_option_edits, edit_options, is_in_use, parse_options, profiles_sharing, read_options,
    GameOption, GameOptionsError, GameOptionsUsage,
};
use std::time::{Duration, SystemTime};
use tempfile::TempDir;

const OPTIONS: &str = "version:4790\n# a comment\nfov:0.5\n\nnot an option\ngraphicsPreset:\"fancy\"\nkey_key.attack:key.mouse.left\nresourcePacks:[\"vanilla\",\"file/a:b.zip\"]\nsomeMod.setting:1\n";

fn option(key: &str, value: &str) -> GameOption {
    GameOption {
        key: key.into(),
        value: value.into(),
    }
}

fn instance_with(options: impl AsRef<[u8]>) -> TempDir {
    let instance = tempfile::tempdir().unwrap();
    std::fs::write(instance.path().join("options.txt"), options).unwrap();
    instance
}

fn options_in(instance: &TempDir) -> String {
    std::fs::read_to_string(instance.path().join("options.txt")).unwrap()
}

#[cfg(unix)]
fn instance_linked_to(target: &TempDir) -> TempDir {
    let instance = tempfile::tempdir().unwrap();
    let link = instance.path().join("options.txt");
    std::os::unix::fs::symlink(target.path().join("options.txt"), link).unwrap();
    instance
}

#[test]
fn options_are_listed_in_file_order_without_comments_and_broken_lines() {
    assert_eq!(
        parse_options(OPTIONS),
        vec![
            option("version", "4790"),
            option("fov", "0.5"),
            option("graphicsPreset", "\"fancy\""),
            option("key_key.attack", "key.mouse.left"),
            option("resourcePacks", "[\"vanilla\",\"file/a:b.zip\"]"),
            option("someMod.setting", "1"),
        ]
    );
}

#[test]
fn windows_line_endings_do_not_end_up_in_values() {
    assert_eq!(
        parse_options("fov:0.5\r\nlang:en_us\r\n"),
        vec![option("fov", "0.5"), option("lang", "en_us")]
    );
}

#[test]
fn an_edit_changes_only_its_own_line() {
    let updated = apply_option_edits(OPTIONS, &[option("fov", "1.0")]).unwrap();
    assert_eq!(updated, Some(OPTIONS.replace("fov:0.5", "fov:1.0")));
}

#[test]
fn several_edits_are_applied_together() {
    let updated =
        apply_option_edits(OPTIONS, &[option("fov", "1.0"), option("someMod.setting", "")]).unwrap();
    assert_eq!(
        updated,
        Some(
            OPTIONS
                .replace("fov:0.5", "fov:1.0")
                .replace("someMod.setting:1", "someMod.setting:")
        )
    );
}

#[test]
fn a_value_may_contain_the_separator() {
    let packs = "[\"file/c:d.zip\"]";
    let updated = apply_option_edits(OPTIONS, &[option("resourcePacks", packs)])
        .unwrap()
        .unwrap();
    assert!(parse_options(&updated).contains(&option("resourcePacks", packs)));
}

#[test]
fn an_edit_with_the_current_value_changes_nothing() {
    assert_eq!(apply_option_edits(OPTIONS, &[option("fov", "0.5")]), Ok(None));
    assert_eq!(apply_option_edits(OPTIONS, &[]), Ok(None));
}

#[test]
fn the_version_cannot_be_edited() {
    assert_eq!(
        apply_option_edits(OPTIONS, &[option("version", "1")]),
        Err(GameOptionsError::ReadOnly("version".into()))
    );
}

#[test]
fn a_line_break_cannot_smuggle_in_another_option() {
    for value in ["1.0\nversion:1", "1.0\r"] {
        assert_eq!(
            apply_option_edits(OPTIONS, &[option("fov", value)]),
            Err(GameOptionsError::LineBreak("fov".into()))
        );
    }
}

#[test]
fn an_option_the_file_does_not_have_is_rejected() {
    assert_eq!(
        apply_option_edits(OPTIONS, &[option("nope", "1")]),
        Err(GameOptionsError::UnknownKey("nope".into()))
    );
}

#[tokio::test]
async fn a_missing_file_is_not_an_error_when_reading() {
    let instance = tempfile::tempdir().unwrap();
    assert_eq!(read_options(instance.path(), None).await.unwrap(), None);
}

#[tokio::test]
async fn editing_a_missing_file_fails_and_does_not_create_it() {
    let instance = tempfile::tempdir().unwrap();
    assert!(edit_options(instance.path(), &[option("fov", "1.0")], &[], None).await.is_err());
    assert!(!instance.path().join("options.txt").exists());
}

#[tokio::test]
async fn an_edit_is_saved_to_disk() {
    let instance = instance_with(OPTIONS);
    edit_options(instance.path(), &[option("fov", "1.0")], &[], None).await.unwrap();
    let saved = read_options(instance.path(), None).await.unwrap().unwrap();
    assert!(saved.contains(&option("fov", "1.0")));
}

#[tokio::test]
async fn a_rejected_edit_leaves_the_file_alone() {
    let instance = instance_with(OPTIONS);
    let edits = [option("fov", "1.0"), option("version", "1")];
    assert!(edit_options(instance.path(), &edits, &[], None).await.is_err());
    assert_eq!(options_in(&instance), OPTIONS);
}

#[tokio::test]
async fn an_edit_without_a_change_keeps_the_modified_time() {
    let instance = instance_with(OPTIONS);
    let path = instance.path().join("options.txt");
    let old = SystemTime::now() - Duration::from_secs(3600);
    let file = std::fs::File::options().write(true).open(&path).unwrap();
    file.set_modified(old).unwrap();
    drop(file);
    let before = std::fs::metadata(&path).unwrap().modified().unwrap();

    edit_options(instance.path(), &[option("fov", "0.5")], &[], None).await.unwrap();

    assert_eq!(std::fs::metadata(&path).unwrap().modified().unwrap(), before);
}

#[tokio::test]
async fn simultaneous_edits_do_not_lose_each_other() {
    let instance = instance_with(OPTIONS);
    let fov = [option("fov", "1.0")];
    let setting = [option("someMod.setting", "2")];
    let (a, b) = tokio::join!(
        edit_options(instance.path(), &fov, &[], None),
        edit_options(instance.path(), &setting, &[], None)
    );
    a.unwrap();
    b.unwrap();
    let saved = read_options(instance.path(), None).await.unwrap().unwrap();
    assert!(saved.contains(&fov[0]) && saved.contains(&setting[0]));
}

#[tokio::test]
async fn a_file_that_is_not_utf8_is_never_rewritten() {
    let content = b"fov:0.5\nresourcePacks:[\"f\xfcr\"]\n";
    let instance = instance_with(content);
    assert!(read_options(instance.path(), None).await.is_err());
    assert!(edit_options(instance.path(), &[option("fov", "1.0")], &[], None).await.is_err());
    assert_eq!(std::fs::read(instance.path().join("options.txt")).unwrap(), content);
}

#[cfg(unix)]
#[tokio::test]
async fn a_linked_file_stays_a_link_and_its_target_is_updated() {
    let target = instance_with(OPTIONS);
    let linked = instance_linked_to(&target);

    edit_options(linked.path(), &[option("fov", "1.0")], &[], None).await.unwrap();

    let link = std::fs::symlink_metadata(linked.path().join("options.txt")).unwrap();
    assert!(link.is_symlink());
    assert!(options_in(&target).contains("fov:1.0\n"));
}

#[tokio::test]
async fn options_are_free_when_nothing_runs() {
    let own = instance_with(OPTIONS);
    assert!(!is_in_use(own.path(), &[]).await);
}

#[tokio::test]
async fn options_are_in_use_while_a_profile_in_the_same_folder_runs() {
    let own = instance_with(OPTIONS);
    let other = instance_with(OPTIONS);
    let active = [other.path().to_path_buf(), own.path().to_path_buf()];
    assert!(is_in_use(own.path(), &active).await);
}

#[tokio::test]
async fn options_are_free_while_a_profile_in_another_folder_runs() {
    let own = instance_with(OPTIONS);
    let other = instance_with(OPTIONS);
    let active = [other.path().to_path_buf()];
    assert!(!is_in_use(own.path(), &active).await);
}

#[tokio::test]
async fn options_are_in_use_before_the_first_launch_has_written_them() {
    let own = tempfile::tempdir().unwrap();
    let active = [own.path().to_path_buf()];
    assert!(is_in_use(own.path(), &active).await);
}

#[cfg(unix)]
#[tokio::test]
async fn options_linked_from_a_running_profile_are_in_use() {
    let own = instance_with(OPTIONS);
    let other = instance_linked_to(&own);
    assert!(is_in_use(own.path(), &[other.path().to_path_buf()]).await);
}

#[tokio::test]
async fn an_edit_is_refused_while_the_options_are_in_use() {
    let own = instance_with(OPTIONS);
    let active = [own.path().to_path_buf()];

    let error = edit_options(own.path(), &[option("fov", "1.0")], &active, None)
        .await
        .unwrap_err();

    assert_eq!(error.to_string(), GameOptionsError::InUse.to_string());
    assert_eq!(
        CommandError::from(error).translatable_key.as_deref(),
        Some("profiles.settings.gameOptions.inUse")
    );
    assert_eq!(options_in(&own), OPTIONS);
}

#[tokio::test]
async fn only_profiles_with_the_same_folder_share_the_options() {
    let own = instance_with(OPTIONS);
    let other = instance_with(OPTIONS);
    let others = vec![
        ("zeta".to_string(), own.path().to_path_buf()),
        ("Elsewhere".to_string(), other.path().to_path_buf()),
        ("Alpha".to_string(), own.path().to_path_buf()),
    ];
    assert_eq!(profiles_sharing(own.path(), others).await, ["Alpha", "zeta"]);
}

#[tokio::test]
async fn options_in_an_own_folder_are_not_shared() {
    let own = instance_with(OPTIONS);
    let other = instance_with(OPTIONS);
    let others = vec![("Other".to_string(), other.path().to_path_buf())];
    assert!(profiles_sharing(own.path(), others).await.is_empty());
}

#[cfg(unix)]
#[tokio::test]
async fn profiles_with_linked_options_share_them() {
    let own = instance_with(OPTIONS);
    let other = instance_linked_to(&own);
    let others = vec![("Linked".to_string(), other.path().to_path_buf())];
    assert_eq!(profiles_sharing(own.path(), others).await, ["Linked"]);
}

#[test]
fn the_usage_is_sent_with_the_names_the_launcher_expects() {
    let usage = GameOptionsUsage {
        in_use: true,
        shared_with: vec!["Alpha".into()],
    };
    assert_eq!(
        serde_json::to_value(usage).unwrap(),
        serde_json::json!({ "inUse": true, "sharedWith": ["Alpha"] })
    );
}
