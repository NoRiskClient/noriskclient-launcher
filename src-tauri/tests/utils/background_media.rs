use noriskclient_launcher_v3_lib::utils::background_media::{import_background, picked_file_path};
use std::path::PathBuf;

#[test]
fn a_picked_file_url_becomes_a_local_path() {
    assert_eq!(
        picked_file_path("file:///var/mobile/Library/Caches/My%20Photo.jpeg"),
        PathBuf::from("/var/mobile/Library/Caches/My Photo.jpeg")
    );
}

#[test]
fn a_picked_plain_path_stays_as_it_is() {
    assert_eq!(picked_file_path("/Users/me/Pictures/sky.png"), PathBuf::from("/Users/me/Pictures/sky.png"));
}

#[tokio::test]
async fn an_imported_background_survives_the_picked_file_being_deleted() {
    let picked = tempfile::tempdir().unwrap();
    let library = tempfile::tempdir().unwrap();
    let source = picked.path().join("IMG_0005.jpeg");
    std::fs::write(&source, b"picture").unwrap();

    let kept = import_background(source.to_str().unwrap(), library.path()).await.unwrap();
    std::fs::remove_file(&source).unwrap();

    assert!(kept.starts_with(library.path()));
    assert_eq!(std::fs::read(&kept).unwrap(), b"picture");
    assert_eq!(kept.extension().unwrap(), "jpeg");
}

#[tokio::test]
async fn a_new_background_replaces_the_previous_one() {
    let picked = tempfile::tempdir().unwrap();
    let library = tempfile::tempdir().unwrap();
    let first = picked.path().join("first.png");
    let second = picked.path().join("second.mp4");
    std::fs::write(&first, b"one").unwrap();
    std::fs::write(&second, b"two").unwrap();

    import_background(first.to_str().unwrap(), library.path()).await.unwrap();
    let kept = import_background(&format!("file://{}", second.display()), library.path()).await.unwrap();

    let files: Vec<_> = std::fs::read_dir(library.path()).unwrap().collect();
    assert_eq!(files.len(), 1);
    assert_eq!(std::fs::read(&kept).unwrap(), b"two");
}

#[tokio::test]
async fn a_missing_picked_file_is_an_error() {
    let library = tempfile::tempdir().unwrap();
    assert!(import_background("/does/not/exist.png", library.path()).await.is_err());
}
