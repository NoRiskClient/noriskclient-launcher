use noriskclient_launcher_v3_lib::minecraft::downloads::mod_resolver::TargetMod;
use noriskclient_launcher_v3_lib::minecraft::downloads::profile_mod_links::{
    link_cached_mods, remove_links_without_mod,
};
use std::fs;
use std::path::{Path, PathBuf};
use tempfile::TempDir;

struct Folders {
    root: TempDir,
}

impl Folders {
    fn new() -> Self {
        let folders = Self { root: tempfile::tempdir().unwrap() };
        fs::create_dir_all(folders.cache()).unwrap();
        folders
    }

    fn cache(&self) -> PathBuf {
        self.root.path().join("mod_cache")
    }

    fn links_root(&self) -> PathBuf {
        self.root.path().join("profile_mods")
    }

    fn links(&self) -> PathBuf {
        self.links_root().join("profile")
    }

    fn cached(&self, name: &str, content: &str) -> TargetMod {
        let path = self.cache().join(name);
        fs::write(&path, content).unwrap();
        target(&path)
    }

    async fn link(&self, mods: &[TargetMod]) -> Vec<PathBuf> {
        link_cached_mods(mods, &self.cache(), &self.links()).await.unwrap()
    }
}

fn target(path: &Path) -> TargetMod {
    TargetMod {
        filename: path.file_name().unwrap().to_string_lossy().into_owned(),
        cache_path: path.to_path_buf(),
        sha1: None,
    }
}

fn names(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

#[tokio::test]
async fn a_mod_sees_only_the_mods_of_its_own_profile() {
    let folders = Folders::new();
    let vehicles = folders.cached("vehicles.jar", "vehicles");
    folders.cached("pack-of-another-profile.jar", "pack");

    let paths = folders.link(&[vehicles]).await;

    assert_eq!(paths, vec![folders.links().join("vehicles.jar")]);
    assert_eq!(names(paths[0].parent().unwrap()), vec!["vehicles.jar"]);
    assert_eq!(fs::read_to_string(&paths[0]).unwrap(), "vehicles");
}

#[tokio::test]
async fn a_switched_off_mod_leaves_the_folder_at_the_next_start() {
    let folders = Folders::new();
    let vehicles = folders.cached("vehicles.jar", "vehicles");
    let pack = folders.cached("pack.jar", "pack");

    folders.link(&[vehicles.clone(), pack]).await;
    assert_eq!(names(&folders.links()), vec!["pack.jar", "vehicles.jar"]);

    folders.link(&[vehicles]).await;
    assert_eq!(names(&folders.links()), vec!["vehicles.jar"]);
    assert!(folders.cache().join("pack.jar").exists());
}

#[tokio::test]
async fn an_old_mod_that_cannot_be_removed_is_left_behind_in_the_old_folder() {
    let folders = Folders::new();
    let vehicles = folders.cached("vehicles.jar", "vehicles");
    let locked = folders.links().join("pack.jar");
    fs::create_dir_all(&locked).unwrap();

    let paths = folders.link(&[vehicles.clone()]).await;
    assert_eq!(names(paths[0].parent().unwrap()), vec!["vehicles.jar"]);
    assert_eq!(folders.link(&[vehicles.clone()]).await, paths);

    fs::remove_dir(&locked).unwrap();
    assert_eq!(folders.link(&[vehicles]).await, vec![folders.links().join("vehicles.jar")]);
}

#[tokio::test]
async fn a_mod_that_was_downloaded_again_is_linked_again() {
    let folders = Folders::new();
    let vehicles = folders.cached("vehicles.jar", "damaged");
    folders.link(&[vehicles.clone()]).await;

    fs::remove_file(&vehicles.cache_path).unwrap();
    folders.cached("vehicles.jar", "downloaded again");

    let paths = folders.link(&[vehicles]).await;
    assert_eq!(fs::read_to_string(&paths[0]).unwrap(), "downloaded again");
}

#[tokio::test]
async fn mods_from_other_folders_keep_their_path_and_order() {
    let folders = Folders::new();
    let own = folders.root.path().join("own.jar");
    fs::write(&own, "own").unwrap();
    let vehicles = folders.cached("vehicles.jar", "vehicles");

    let paths = folders.link(&[target(&own), vehicles]).await;

    assert_eq!(paths, vec![own, folders.links().join("vehicles.jar")]);
    assert_eq!(names(&folders.links()), vec!["vehicles.jar"]);
}

#[tokio::test]
async fn a_mod_that_cannot_be_linked_is_loaded_from_the_cache() {
    let folders = Folders::new();
    let missing = target(&folders.cache().join("missing.jar"));

    assert_eq!(folders.link(&[missing.clone()]).await, vec![missing.cache_path]);
}

#[tokio::test]
async fn cleanup_frees_mods_that_left_the_cache() {
    let folders = Folders::new();
    let vehicles = folders.cached("vehicles.jar", "vehicles");
    let pack = folders.cached("pack.jar", "pack");
    folders.link(&[vehicles, pack.clone()]).await;
    let deleted_profile = folders.links_root().join("deleted");
    link_cached_mods(&[pack.clone()], &folders.cache(), &deleted_profile).await.unwrap();
    fs::create_dir(deleted_profile.join("unpacked")).unwrap();
    fs::write(deleted_profile.join("unpacked").join("model.json"), "model").unwrap();

    fs::remove_file(&pack.cache_path).unwrap();
    remove_links_without_mod(&folders.links_root(), &folders.cache()).await.unwrap();

    assert_eq!(names(&folders.links()), vec!["vehicles.jar"]);
    assert!(!deleted_profile.exists());
}

#[tokio::test]
async fn files_a_mod_unpacks_next_to_itself_stay_in_the_folder_of_the_profile() {
    let folders = Folders::new();
    let vehicles = folders.cached("vehicles.jar", "vehicles");
    let first = folders.link(&[vehicles.clone()]).await;
    fs::create_dir(folders.links().join("unpacked")).unwrap();
    fs::write(folders.links().join("vehicles.json"), "settings").unwrap();

    assert_eq!(folders.link(&[vehicles]).await, first);
    assert_eq!(names(&folders.links()), vec!["unpacked", "vehicles.jar", "vehicles.json"]);
}
