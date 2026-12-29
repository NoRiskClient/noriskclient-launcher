use noriskclient_launcher_v3_lib::utils::path_utils::*;

#[test]
fn keeps_names_the_jvm_can_receive() {
    assert_eq!(to_launchable_ascii("Create+ 6.0"), "Create+ 6.0");
    assert_eq!(
        to_launchable_ascii("BattleArmory TACZ"),
        "BattleArmory TACZ"
    );
}

#[test]
fn transliterates_other_scripts() {
    assert_eq!(
        to_launchable_ascii("\u{7ea2}\u{77f3}\u{751f}\u{7535}\u{4f18}\u{5316}26.2"),
        "Hong Shi Sheng Dian You Hua 26.2"
    );
    assert!(to_launchable_ascii("\u{041c}\u{043e}\u{0439}").starts_with("Moi"));
}

#[test]
fn derives_a_stable_name_when_nothing_is_left() {
    let empty = to_launchable_ascii("");
    assert!(empty.starts_with("profile-"), "got {empty}");
    assert_eq!(empty, to_launchable_ascii(""));
}

#[tokio::test]
async fn a_level_lists_only_the_direct_entries_folders_first() {
    let root = tempfile::tempdir().expect("temp dir");
    let assets = root.path().join("NoRiskClient").join("assets");
    std::fs::create_dir_all(&assets).expect("assets");
    std::fs::write(assets.join("a.png"), b"x").expect("asset");
    std::fs::write(root.path().join("options.txt"), b"abc").expect("options");
    std::fs::write(root.path().join(".hidden"), b"x").expect("hidden");

    let level = get_directory_level(root.path(), false).await.expect("level");

    let names: Vec<_> = level.children.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names, ["NoRiskClient", "options.txt"]);
    assert!(level.children[0].is_dir && level.children[0].children.is_empty());
    assert_eq!(level.children[1].size, 3);

    let nested = get_directory_level(&root.path().join("NoRiskClient"), false).await.expect("nested");
    assert_eq!(nested.children[0].path, assets);
}

#[tokio::test]
async fn the_size_of_a_folder_counts_everything_below_it() {
    let root = tempfile::tempdir().expect("temp dir");
    let region = root.path().join("saves").join("World").join("region");
    std::fs::create_dir_all(&region).expect("region");
    std::fs::write(region.join("r.0.0.mca"), [0; 40]).expect("region file");
    std::fs::write(root.path().join("options.txt"), b"abc").expect("options");

    assert_eq!(calculate_dir_size_recursively(root.path()).await.expect("size"), 43);
    assert_eq!(calculate_dir_size_recursively(&region).await.expect("size"), 40);
    assert_eq!(calculate_dir_size_recursively(&root.path().join("missing")).await.expect("size"), 0);
}

#[cfg(windows)]
fn junction(link: &std::path::Path, target: &std::path::Path) {
    let status = std::process::Command::new("cmd")
        .args(["/c", "mklink", "/J"])
        .arg(link)
        .arg(target)
        .output()
        .expect("mklink");
    assert!(status.status.success(), "{}", String::from_utf8_lossy(&status.stderr));
}

#[cfg(windows)]
#[tokio::test]
async fn a_folder_linking_back_into_the_profile_is_listed_once() {
    let root = tempfile::tempdir().expect("temp dir");
    let profile = root.path().join("profile");
    std::fs::create_dir_all(profile.join("mods")).expect("mods");
    std::fs::write(profile.join("mods").join("a.jar"), b"x").expect("jar");
    junction(&profile.join("loop"), &profile);

    let tree = tokio::time::timeout(
        std::time::Duration::from_secs(10),
        get_directory_structure(&profile, false),
    )
    .await
    .expect("the scan must not walk the loop")
    .expect("scan");

    let looped = tree.children.iter().find(|c| c.name == "loop").expect("loop listed");
    assert!(looped.children.is_empty());
    let mods = tree.children.iter().find(|c| c.name == "mods").expect("mods listed");
    assert_eq!(mods.children.len(), 1);
}

#[cfg(windows)]
#[tokio::test]
async fn a_folder_linked_from_elsewhere_still_shows_its_files() {
    let root = tempfile::tempdir().expect("temp dir");
    let shared = root.path().join("shared-config");
    std::fs::create_dir_all(&shared).expect("shared");
    std::fs::write(shared.join("options.txt"), b"x").expect("file");
    let profile = root.path().join("profile");
    std::fs::create_dir_all(&profile).expect("profile");
    junction(&profile.join("config"), &shared);

    let tree = get_directory_structure(&profile, false).await.expect("scan");

    let config = tree.children.iter().find(|c| c.name == "config").expect("config listed");
    assert_eq!(config.children.len(), 1);
}

#[cfg(windows)]
#[tokio::test]
async fn duplicating_a_profile_that_links_back_into_itself_finishes() {
    let root = tempfile::tempdir().expect("temp dir");
    let profile = root.path().join("profile");
    std::fs::create_dir_all(profile.join("mods")).expect("mods");
    std::fs::write(profile.join("mods").join("a.jar"), b"x").expect("jar");
    junction(&profile.join("loop"), &profile);
    let copy = root.path().join("copy");

    tokio::time::timeout(
        std::time::Duration::from_secs(10),
        copy_dir_recursively(&profile, &copy, std::sync::Arc::new(tokio::sync::Semaphore::new(4))),
    )
    .await
    .expect("the copy must not walk the loop")
    .expect("copy");

    assert!(copy.join("mods").join("a.jar").is_file());
    assert_eq!(std::fs::read_dir(copy.join("loop")).expect("loop copied").count(), 0);
}

#[cfg(windows)]
#[tokio::test]
async fn duplicating_a_profile_keeps_files_of_folders_linked_from_elsewhere() {
    let root = tempfile::tempdir().expect("temp dir");
    let shared = root.path().join("shared-config");
    std::fs::create_dir_all(&shared).expect("shared");
    std::fs::write(shared.join("options.txt"), b"x").expect("file");
    let profile = root.path().join("profile");
    std::fs::create_dir_all(&profile).expect("profile");
    junction(&profile.join("config"), &shared);
    let copy = root.path().join("copy");

    copy_dir_recursively(&profile, &copy, std::sync::Arc::new(tokio::sync::Semaphore::new(4)))
        .await
        .expect("copy");

    assert!(copy.join("config").join("options.txt").is_file());
}

#[tokio::test]
async fn copying_new_files_keeps_what_is_already_there() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("downloads");
    let target = dir.path().join("profile").join("schematics");
    std::fs::create_dir_all(&source).unwrap();
    std::fs::create_dir_all(&target).unwrap();
    std::fs::write(source.join("house.litematic"), "new").unwrap();
    std::fs::write(source.join("tower.litematic"), "new").unwrap();
    std::fs::write(target.join("house.litematic"), "old").unwrap();

    let sources = [source.join("house.litematic"), source.join("tower.litematic")];
    let skipped = copy_new_files(&sources, &target).await.unwrap();

    assert_eq!(skipped, ["house.litematic"]);
    assert_eq!(std::fs::read_to_string(target.join("house.litematic")).unwrap(), "old");
    assert_eq!(std::fs::read_to_string(target.join("tower.litematic")).unwrap(), "new");
}

fn io_limit() -> std::sync::Arc<tokio::sync::Semaphore> {
    std::sync::Arc::new(tokio::sync::Semaphore::new(4))
}

#[tokio::test]
async fn duplicating_a_profile_copies_every_file() {
    let root = tempfile::tempdir().expect("temp dir");
    let profile = root.path().join("profile");
    std::fs::create_dir_all(profile.join("saves/world")).expect("world");
    std::fs::write(profile.join("options.txt"), b"abc").expect("options");
    std::fs::write(profile.join("saves/world/level.dat"), b"level").expect("level");
    let copy = root.path().join("copy");

    let copied = copy_profile_dir(&profile, &copy, io_limit()).await.expect("copy");

    assert_eq!(copied, 2);
    assert_eq!(std::fs::read(copy.join("saves/world/level.dat")).expect("copied"), b"level");
}

#[cfg(unix)]
#[tokio::test]
async fn duplicating_a_profile_larger_than_the_disk_is_refused_and_leaves_nothing() {
    use noriskclient_launcher_v3_lib::error::AppError;

    let root = tempfile::tempdir().expect("temp dir");
    let profile = root.path().join("profile");
    std::fs::create_dir_all(&profile).expect("profile");
    std::fs::write(profile.join("options.txt"), b"abc").expect("options");
    std::fs::File::create(profile.join("huge.bin"))
        .and_then(|file| file.set_len(8 << 40))
        .expect("sparse file");
    let copy = root.path().join("copy");

    let result =
        remove_dir_on_failure(&copy, copy_profile_dir(&profile, &copy, io_limit())).await;

    assert!(matches!(result, Err(AppError::InsufficientDiskSpace { .. })), "{result:?}");
    assert!(!copy.exists());
}

#[cfg(unix)]
#[tokio::test]
async fn a_file_that_cannot_be_copied_leaves_no_half_profile() {
    let root = tempfile::tempdir().expect("temp dir");
    let profile = root.path().join("profile");
    std::fs::create_dir_all(profile.join("mods")).expect("mods");
    for index in 0..20 {
        std::fs::write(profile.join("mods").join(format!("{index}.jar")), b"x").expect("jar");
    }
    let copy = root.path().join("copy");
    std::fs::create_dir_all(copy.join("mods/7.jar")).expect("blocked target");

    let result =
        remove_dir_on_failure(&copy, copy_profile_dir(&profile, &copy, io_limit())).await;

    assert!(result.is_err());
    assert!(!copy.exists());
}

#[test]
fn a_disabled_mod_file_stays_disabled_after_a_version_switch() {
    let mods = std::path::Path::new("mods");
    let replaced = |current: &str| replacement_path(&mods.join(current), "sodium-2.jar");
    assert_eq!(replaced("sodium-1.jar.disabled"), mods.join("sodium-2.jar.disabled"));
    assert_eq!(replaced("sodium-1.jar"), mods.join("sodium-2.jar"));
}

#[tokio::test]
async fn a_mod_that_ends_in_zip_is_added_as_jar() {
    let root = tempfile::tempdir().expect("tempdir");
    let mods = root.path().join("mods");
    std::fs::create_dir(&mods).expect("mods");
    let (mut added, mut skipped) = (0, 0);

    for name in ["minimap-1.2.ZIP", "sodium.jar", "notes.txt"] {
        let source = root.path().join(name);
        std::fs::write(&source, name).expect("source");
        copy_local_mod(&source, &mods, uuid::Uuid::new_v4(), &mut added, &mut skipped).await;
    }

    assert_eq!((added, skipped), (2, 1));
    assert_eq!(std::fs::read(mods.join("minimap-1.2.jar")).expect("jar"), b"minimap-1.2.ZIP");
    assert!(mods.join("sodium.jar").is_file());
    assert!(root.path().join("minimap-1.2.ZIP").is_file());
}
