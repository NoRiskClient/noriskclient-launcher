use crate::harness::*;
use noriskclient_launcher_v3_lib::sync::model::{DetachMode, MergeFormat, SyncTargetKind};
use noriskclient_launcher_v3_lib::utils::game_options::{edit_options, read_options, GameOption};

const TARGET: &str = "options.txt";

fn merge_kind() -> SyncTargetKind {
    SyncTargetKind::FileMerge {
        format: MergeFormat::MinecraftOptions,
        local_keys: vec![
            "resourcePacks".to_string(),
            "incompatibleResourcePacks".to_string(),
        ],
    }
}

async fn setup() -> Shared {
    shared(merge_kind(), TARGET).await
}

fn line(doc: &str, key: &str) -> Option<String> {
    doc.lines()
        .find(|l| l.starts_with(&format!("{}:", key)))
        .map(|l| l.split_once(':').unwrap().1.to_string())
}

async fn value(path: &std::path::Path, key: &str) -> Option<String> {
    read(path).await.and_then(|doc| line(&doc, key))
}

#[tokio::test]
async fn a_setting_i_changed_reaches_the_other_profile() {
    let s = setup().await;
    let alice = s.player("alice");
    let bob = s.player("bob");

    write(&alice.file(TARGET), "renderDistance:16\nmaxFps:120\n").await;
    s.launch(&alice).await;

    write(&bob.file(TARGET), "renderDistance:8\nmaxFps:60\n").await;
    touch_older(&bob.file(TARGET)).await;
    s.launch(&bob).await;

    assert_eq!(
        value(&bob.file(TARGET), "renderDistance").await.as_deref(),
        Some("16"),
        "the shared setting never arrived",
    );
}

#[tokio::test]
async fn my_resource_packs_stay_mine() {
    let s = setup().await;
    let alice = s.player("alice");
    let bob = s.player("bob");

    write(
        &alice.file(TARGET),
        "renderDistance:16\nresourcePacks:[\"alice pack\"]\n",
    )
    .await;
    s.launch(&alice).await;

    write(
        &bob.file(TARGET),
        "renderDistance:8\nresourcePacks:[\"bob pack\"]\n",
    )
    .await;
    touch_older(&bob.file(TARGET)).await;
    s.launch(&bob).await;

    assert_eq!(
        value(&bob.file(TARGET), "resourcePacks").await.as_deref(),
        Some("[\"bob pack\"]"),
        "someone else's resource packs were forced onto this profile",
    );
    assert_eq!(
        value(&bob.file(TARGET), "renderDistance").await.as_deref(),
        Some("16"),
        "the shared setting should still have arrived",
    );
}

#[tokio::test]
async fn my_resource_packs_are_not_pushed_into_the_pack() {
    let s = setup().await;
    let alice = s.player("alice");

    write(
        &alice.file(TARGET),
        "renderDistance:16\nresourcePacks:[\"alice pack\"]\n",
    )
    .await;
    s.launch(&alice).await;

    assert_eq!(
        value(&s.master, "renderDistance").await.as_deref(),
        Some("16"),
    );
    assert_eq!(
        value(&s.master, "resourcePacks").await,
        None,
        "a local only key leaked into the shared file",
    );
}

#[tokio::test]
async fn a_setting_only_i_have_is_kept() {
    let s = setup().await;
    let alice = s.player("alice");

    write(&s.master, "renderDistance:16\n").await;
    write(&alice.file(TARGET), "renderDistance:8\nmyOwnSetting:yes\n").await;
    touch_older(&alice.file(TARGET)).await;

    s.launch(&alice).await;

    assert_eq!(
        value(&alice.file(TARGET), "myOwnSetting").await.as_deref(),
        Some("yes"),
        "a setting the pack does not know was dropped",
    );
    assert_eq!(
        value(&alice.file(TARGET), "renderDistance")
            .await
            .as_deref(),
        Some("16"),
    );
}

#[tokio::test]
async fn a_profile_without_the_file_gets_the_shared_settings() {
    let s = setup().await;
    let alice = s.player("alice");
    write(&s.master, "renderDistance:16\nmaxFps:240\n").await;

    s.launch(&alice).await;

    assert_eq!(
        value(&alice.file(TARGET), "maxFps").await.as_deref(),
        Some("240"),
    );
}

#[tokio::test]
async fn my_newer_setting_is_not_replaced_by_an_older_shared_one() {
    let s = setup().await;
    let alice = s.player("alice");

    write(&s.master, "renderDistance:8\n").await;
    write(&alice.file(TARGET), "renderDistance:32\n").await;
    touch_older(&s.master).await;

    s.launch(&alice).await;

    assert_eq!(
        value(&alice.file(TARGET), "renderDistance")
            .await
            .as_deref(),
        Some("32"),
        "an older shared value overwrote the newer local one",
    );
}

#[tokio::test]
async fn launching_twice_changes_nothing() {
    let s = setup().await;
    let alice = s.player("alice");
    write(&alice.file(TARGET), "renderDistance:16\n").await;

    s.launch(&alice).await;
    let after_first = read(&alice.file(TARGET)).await;
    let outcome = s.launch(&alice).await;

    assert!(!outcome.changed, "an unchanged file was merged again");
    assert_eq!(read(&alice.file(TARGET)).await, after_first);
}

#[tokio::test]
async fn turning_the_pack_off_leaves_my_settings_in_place() {
    let s = setup().await;
    let alice = s.player("alice");
    write(&s.master, "renderDistance:16\n").await;

    s.launch(&alice).await;
    s.unsubscribe(&alice, DetachMode::KeepCopy).await;

    assert_eq!(
        value(&alice.file(TARGET), "renderDistance")
            .await
            .as_deref(),
        Some("16"),
        "unsubscribing emptied the settings file",
    );
}

#[tokio::test]
async fn what_two_profiles_changed_separately_both_survive() {
    let s = setup().await;
    let alice = s.player("alice");
    let bob = s.player("bob");

    write(&alice.file(TARGET), "renderDistance:16\n").await;
    s.launch(&alice).await;

    write(&bob.file(TARGET), "maxFps:240\n").await;
    s.launch(&bob).await;

    assert_eq!(
        value(&bob.file(TARGET), "maxFps").await.as_deref(),
        Some("240"),
        "the profile's own change was lost",
    );
    assert_eq!(
        value(&s.master, "renderDistance").await.as_deref(),
        Some("16"),
        "the other profile's change was lost from the pack",
    );
}

async fn edit_in_launcher(s: &Shared, player: &Player, other: &Player, key: &str, value: &str) {
    let shared = s.shared_options(player, &[other.as_subscriber()]);
    let edit = GameOption {
        key: key.to_string(),
        value: value.to_string(),
    };
    edit_options(&player.instance, &[edit], &[], Some(&shared))
        .await
        .unwrap();
}

async fn shown_in_launcher(s: &Shared, player: &Player, other: &Player, key: &str) -> Option<String> {
    let shared = s.shared_options(player, &[other.as_subscriber()]);
    let options = read_options(&player.instance, Some(&shared)).await.unwrap()?;
    options
        .into_iter()
        .find(|option| option.key == key)
        .map(|option| option.value)
}

#[tokio::test]
async fn an_edit_in_the_launcher_keeps_what_another_profile_changed_later() {
    let s = setup().await;
    let alice = s.player("alice");
    let bob = s.player("bob");
    write(&s.master, "fov:0.0\nrenderDistance:12\n").await;
    write(&alice.file(TARGET), "fov:0.0\nrenderDistance:12\n").await;
    write(&bob.file(TARGET), "fov:1.0\nrenderDistance:12\n").await;
    touch_older(&s.master).await;
    touch_older(&s.master).await;
    touch_older(&alice.file(TARGET)).await;
    touch_older(&alice.file(TARGET)).await;
    touch_older(&bob.file(TARGET)).await;

    edit_in_launcher(&s, &alice, &bob, "renderDistance", "20").await;
    s.launch_with(&alice, &[bob.as_subscriber()]).await;
    s.launch_with(&bob, &[alice.as_subscriber()]).await;

    for file in [&alice.file(TARGET), &bob.file(TARGET), &s.master] {
        assert_eq!(
            value(file, "fov").await.as_deref(),
            Some("1.0"),
            "the launcher edit brought an outdated setting back in {}",
            file.display(),
        );
        assert_eq!(
            value(file, "renderDistance").await.as_deref(),
            Some("20"),
            "the launcher edit did not reach {}",
            file.display(),
        );
    }
}

#[tokio::test]
async fn the_launcher_shows_what_the_next_launch_will_use() {
    let s = setup().await;
    let alice = s.player("alice");
    let bob = s.player("bob");
    write(&alice.file(TARGET), "fov:0.0\nresourcePacks:[\"alice pack\"]\n").await;
    write(&bob.file(TARGET), "fov:1.0\nresourcePacks:[\"bob pack\"]\n").await;
    touch_older(&alice.file(TARGET)).await;
    let before = read(&alice.file(TARGET)).await;

    assert_eq!(
        shown_in_launcher(&s, &alice, &bob, "fov").await.as_deref(),
        Some("1.0"),
    );
    assert_eq!(
        shown_in_launcher(&s, &alice, &bob, "resourcePacks").await.as_deref(),
        Some("[\"alice pack\"]"),
        "a local only key of another profile was shown",
    );
    assert_eq!(
        read(&alice.file(TARGET)).await,
        before,
        "looking at the options changed them",
    );
}

#[tokio::test]
async fn an_edit_in_the_launcher_does_not_bring_in_older_shared_settings() {
    let s = setup().await;
    let alice = s.player("alice");
    let bob = s.player("bob");
    write(&alice.file(TARGET), "fov:0.0\nrenderDistance:12\n").await;
    write(&bob.file(TARGET), "fov:1.0\nrenderDistance:12\n").await;
    touch_older(&bob.file(TARGET)).await;

    edit_in_launcher(&s, &alice, &bob, "renderDistance", "20").await;

    assert_eq!(
        text(&alice.file(TARGET)).await,
        "fov:0.0\nrenderDistance:20\n",
    );
}

#[tokio::test]
async fn a_profile_that_was_never_launched_has_no_options_to_show() {
    let s = setup().await;
    let alice = s.player("alice");
    let bob = s.player("bob");
    write(&bob.file(TARGET), "fov:1.0\n").await;

    assert_eq!(shown_in_launcher(&s, &alice, &bob, "fov").await, None);
    assert!(!alice.file(TARGET).exists());
}
