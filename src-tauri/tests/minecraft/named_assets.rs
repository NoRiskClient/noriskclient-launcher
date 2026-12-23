use noriskclient_launcher_v3_lib::minecraft::downloads::named_assets::place_named_assets;
use noriskclient_launcher_v3_lib::minecraft::dto::piston_meta::AssetIndexContent;
use serde_json::{json, Value};
use std::fs;
use std::path::PathBuf;

const HASH: &str = "ab12";
const NAME: &str = "lang/de_DE.lang";

struct Fixture {
    dir: tempfile::TempDir,
}

impl Fixture {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let objects = dir.path().join("assets/objects/ab");
        fs::create_dir_all(&objects).unwrap();
        fs::write(objects.join(HASH), "Deutsch").unwrap();
        Self { dir }
    }

    fn assets(&self) -> PathBuf {
        self.dir.path().join("assets")
    }

    fn game(&self) -> PathBuf {
        self.dir.path().join("game")
    }

    async fn place(&self, mut index: Value, name: &str) -> Option<PathBuf> {
        index["objects"] = json!({ name: { "hash": HASH, "size": 7 } });
        let index: AssetIndexContent = serde_json::from_value(index).unwrap();
        place_named_assets(index, "legacy", &self.assets(), &self.game())
            .await
            .ok()
    }
}

#[tokio::test]
async fn virtual_index_gets_readable_names_in_the_shared_assets() {
    let fixture = Fixture::new();
    let dir = fixture.place(json!({ "virtual": true }), NAME).await.unwrap();

    assert_eq!(dir, fixture.assets().join("virtual/legacy"));
    assert_eq!(fs::read_to_string(dir.join(NAME)).unwrap(), "Deutsch");
    assert_eq!(fs::read_dir(dir.join("lang")).unwrap().count(), 1);
}

#[tokio::test]
async fn resources_index_fills_the_game_folder_and_keeps_own_files() {
    let fixture = Fixture::new();
    let index = json!({ "map_to_resources": true });
    let dir = fixture.place(index.clone(), NAME).await.unwrap();
    let file = dir.join(NAME);

    assert_eq!(dir, fixture.game().join("resources"));
    assert_eq!(fs::read_to_string(&file).unwrap(), "Deutsch");

    fs::write(&file, "my own").unwrap();
    fixture.place(index, NAME).await.unwrap();

    assert_eq!(fs::read_to_string(&file).unwrap(), "my own");
    let object = fixture.assets().join("objects/ab").join(HASH);
    assert_eq!(fs::read_to_string(object).unwrap(), "Deutsch");
}

#[tokio::test]
async fn current_index_leaves_the_assets_as_they_are() {
    let fixture = Fixture::new();
    let dir = fixture.place(json!({}), NAME).await.unwrap();

    assert_eq!(dir, fixture.assets());
    assert!(!fixture.assets().join("virtual").exists());
    assert!(!fixture.game().exists());
}

#[tokio::test]
async fn names_that_leave_the_folder_are_refused() {
    let fixture = Fixture::new();

    assert!(fixture.place(json!({ "virtual": true }), "../../outside").await.is_none());
    assert!(!fixture.assets().join("outside").exists());
}
