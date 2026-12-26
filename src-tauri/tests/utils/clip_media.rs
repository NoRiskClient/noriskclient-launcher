use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use image::{DynamicImage, ImageFormat, Rgba, RgbaImage};
use noriskclient_launcher_v3_lib::error::{AppError, CommandError};
use noriskclient_launcher_v3_lib::utils::clip_media::*;

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("nrc-clip-media-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn put(dir: &Path, name: &str, bytes: &[u8]) -> PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, bytes).unwrap();
    path
}

fn wav() -> Vec<u8> {
    let mut bytes = b"RIFF\x24\0\0\0WAVEfmt ".to_vec();
    bytes.extend_from_slice(&[0; 40]);
    bytes
}

fn encoded(picture: &DynamicImage, format: ImageFormat) -> Vec<u8> {
    let mut bytes = Vec::new();
    picture.write_to(&mut Cursor::new(&mut bytes), format).unwrap();
    bytes
}

fn problem_of(result: Result<impl std::fmt::Debug, AppError>) -> (String, Option<Vec<String>>) {
    let error = CommandError::from(result.unwrap_err());
    assert_eq!(error.kind, "ClipMedia", "{}", error.message);
    (error.translatable_key.unwrap(), error.args)
}

fn age(path: &Path) {
    let file = std::fs::File::options().write(true).open(path).unwrap();
    file.set_modified(SystemTime::now() - UNUSED_SHELTER * 2).unwrap();
}

#[test]
fn a_song_is_copied_once_and_outlives_its_original() {
    let dir = temp_dir("copy");
    let library = dir.join("library");
    let first = put(&dir, "My song.wav", &wav());
    let second = put(&dir, "Other name.mp3", &wav());

    let song = import(&library, &first, MediaKind::Song).unwrap();
    assert_eq!(song.label, "My song");
    assert!(song.file.ends_with(".wav"));
    let again = import(&library, &second, MediaKind::Song).unwrap();
    assert_eq!(again.file, song.file, "the same content is the same file, whatever it was called");
    assert_eq!(std::fs::read_dir(&library).unwrap().count(), 1);

    std::fs::remove_file(first).unwrap();
    let path = stored(&library, &song.file, MediaKind::Song).unwrap();
    assert_eq!(std::fs::read(path).unwrap(), wav());
}

#[test]
fn a_damaged_copy_is_replaced() {
    let dir = temp_dir("damaged");
    let source = put(&dir, "song.wav", &wav());
    let library = dir.join("library");
    let song = import(&library, &source, MediaKind::Song).unwrap();
    std::fs::write(&song.path, b"half").unwrap();
    import(&library, &source, MediaKind::Song).unwrap();
    assert_eq!(std::fs::read(&song.path).unwrap(), wav());
}

#[test]
fn the_content_decides_what_a_song_is() {
    let padded = |start: &[u8]| [start, &[0; 40]].concat();
    let tagged = |start: &[u8]| [b"ID3\x04\0\0\0\0\0\x0a".as_slice(), &[0; 10], start, &[0; 40]].concat();
    for (bytes, expected) in [
        (wav(), Some("wav")),
        (padded(b"fLaC"), Some("flac")),
        (padded(b"\0\0\0\x20ftypM4A "), Some("m4a")),
        (padded(&[0xFF, 0xF1]), Some("aac")),
        (padded(&[0xFF, 0xF9]), Some("aac")),
        (padded(&[0xFF, 0xFB]), Some("mp3")),
        (padded(&[0xFF, 0xF3]), Some("mp3")),
        (tagged(&[0xFF, 0xFB]), Some("mp3")),
        (tagged(b"fLaC"), Some("flac")),
        (padded(b"OggS"), None),
        (padded(b"#EXTM3U"), None),
        (padded(b"\x89PNG"), None),
        (b"ID3".to_vec(), None),
        (b"ID3\x04\0\0\x7f\x7f\x7f\x7f".to_vec(), None),
        (Vec::new(), None),
    ] {
        assert_eq!(song_type(&bytes), expected, "{:?}", &bytes[..bytes.len().min(12)]);
    }
}

#[test]
fn what_cannot_be_used_is_refused_by_name_and_leaves_nothing_behind() {
    let dir = temp_dir("refused");
    let library = dir.join("library");
    let text = put(&dir, "song.mp3", &[b'a'; 100]);
    let huge = dir.join("huge.wav");
    std::fs::write(&huge, wav()).unwrap();
    std::fs::File::options().write(true).open(&huge).unwrap().set_len(MAX_SONG_BYTES + 1).unwrap();

    assert_eq!(problem_of(import(&library, &text, MediaKind::Song)).0, "clips.editor.media.not_a_song");
    assert_eq!(problem_of(import(&library, &text, MediaKind::Picture)).0, "clips.editor.media.not_a_picture");
    assert_eq!(
        problem_of(import(&library, &huge, MediaKind::Song)),
        ("clips.editor.media.too_large".into(), Some(vec!["200".into()]))
    );
    for missing in [dir.join("nowhere.mp3"), dir.clone()] {
        assert_eq!(problem_of(import(&library, &missing, MediaKind::Song)).0, "clips.editor.media.unreadable");
    }
    assert!(!library.exists());
}

#[test]
fn only_names_from_this_folder_open_a_file() {
    let dir = temp_dir("names");
    let library = dir.join("library");
    let song = import(&library, &put(&dir, "song.wav", &wav()), MediaKind::Song).unwrap();
    put(&dir, "secret.wav", &wav());

    let hash = song.file.trim_end_matches(".wav");
    let outside = dir.join("secret.wav").display().to_string();
    for name in [
        "",
        ".",
        "../secret.wav",
        outside.as_str(),
        &format!("../library/{}", song.file),
        &format!("{hash}.mp3"),
        &format!("{hash}.wav/."),
        &format!("{}.wav", hash.to_uppercase()),
        &format!("{}.wav", "0".repeat(32)),
    ] {
        assert_eq!(problem_of(stored(&library, name, MediaKind::Song)).0, "clips.editor.media.song_gone", "{name}");
    }
    assert_eq!(
        problem_of(stored(&library, &song.file, MediaKind::Picture)).0,
        "clips.editor.media.picture_gone"
    );
}

#[test]
fn every_picture_is_kept_as_a_png_with_its_transparency() {
    let dir = temp_dir("pictures");
    let library = dir.join("library");
    let mut picture = RgbaImage::from_pixel(40, 20, Rgba([200, 30, 60, 255]));
    picture.put_pixel(0, 0, Rgba([10, 20, 30, 0]));
    picture.put_pixel(1, 0, Rgba([10, 20, 30, 128]));
    let picture = DynamicImage::ImageRgba8(picture);

    for (name, format) in [("a.png", ImageFormat::Png), ("b.webp", ImageFormat::WebP)] {
        let source = put(&dir, name, &encoded(&picture, format));
        let kept = import(&library, &source, MediaKind::Picture).unwrap();
        assert!(kept.file.ends_with(".png"));
        assert_eq!(image::open(&kept.path).unwrap().into_rgba8(), picture.to_rgba8(), "{name}");
    }

    let jpeg = encoded(&DynamicImage::ImageRgb8(picture.to_rgb8()), ImageFormat::Jpeg);
    let kept = import(&library, &put(&dir, "c.jpg", &jpeg), MediaKind::Picture).unwrap();
    let kept = image::open(&kept.path).unwrap();
    assert_eq!((kept.width(), kept.height()), (40, 20));

    let gif = encoded(&picture, ImageFormat::Bmp);
    let refused = import(&library, &put(&dir, "d.png", &gif), MediaKind::Picture);
    assert_eq!(problem_of(refused).0, "clips.editor.media.not_a_picture");
}

#[test]
fn a_photo_held_upright_stays_upright() {
    let dir = temp_dir("upright");
    let jpeg = encoded(&DynamicImage::new_rgb8(40, 20), ImageFormat::Jpeg);
    let exif: &[u8] = b"Exif\0\0MM\0\x2a\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01\0\x06\0\0\0\0\0\0";
    let mut turned = jpeg[..2].to_vec();
    turned.extend_from_slice(&[0xFF, 0xE1]);
    turned.extend_from_slice(&(exif.len() as u16 + 2).to_be_bytes());
    turned.extend_from_slice(exif);
    turned.extend_from_slice(&jpeg[2..]);

    let kept = import(&dir.join("library"), &put(&dir, "photo.jpg", &turned), MediaKind::Picture).unwrap();
    assert_eq!(image::image_dimensions(kept.path).unwrap(), (20, 40));
}

#[test]
fn a_big_picture_is_shrunk_and_an_absurd_one_refused() {
    let dir = temp_dir("big");
    let library = dir.join("library");
    let mut wide = RgbaImage::from_pixel(3000, 1500, Rgba([0, 0, 0, 0]));
    for (x, _, pixel) in wide.enumerate_pixels_mut() {
        if x < 1501 {
            *pixel = Rgba([255, 255, 255, 255]);
        }
    }
    let source = put(&dir, "wide.png", &encoded(&DynamicImage::ImageRgba8(wide), ImageFormat::Png));
    let kept = image::open(import(&library, &source, MediaKind::Picture).unwrap().path).unwrap().into_rgba8();
    assert_eq!(kept.dimensions(), (1024, 512));
    assert!(
        kept.pixels().filter(|pixel| pixel[3] > 8).all(|pixel| pixel[0] > 245),
        "the invisible colour bled into the edge"
    );

    let absurd = DynamicImage::new_luma8(MAX_PICTURE_SIDE + 1, 1);
    let source = put(&dir, "absurd.png", &encoded(&absurd, ImageFormat::Png));
    assert_eq!(
        problem_of(import(&library, &source, MediaKind::Picture)),
        ("clips.editor.media.too_many_pixels".into(), Some(vec!["8192".into()]))
    );
}

#[test]
fn every_built_in_sticker_can_be_used_and_others_do_not_exist() {
    let library = temp_dir("stickers").join("library");
    let shown = Path::new(env!("CARGO_MANIFEST_DIR")).join("../public/stickers");
    let mut names = 0;
    for entry in std::fs::read_dir(shown).unwrap() {
        let name = entry.unwrap().path().file_stem().unwrap().to_string_lossy().into_owned();
        let made = sticker(&library, &name).unwrap();
        assert_eq!(made.size, Some((512, 512)), "{name}");
        assert!(stored(&library, &made.file, MediaKind::Picture).is_ok());
        names += 1;
    }
    assert_eq!(names, 12);
    for unknown in ["", "../heart", "HEART"] {
        assert!(sticker(&library, unknown).is_err());
    }
}

#[test]
fn tidying_removes_only_old_files_no_draft_mentions() {
    let dir = temp_dir("tidy");
    let (library, drafts) = (dir.join("library"), dir.join("drafts"));
    std::fs::create_dir_all(&drafts).unwrap();
    let song = |tail: u8| {
        let source = put(&dir, "song.wav", &[wav(), vec![tail]].concat());
        import(&library, &source, MediaKind::Song).unwrap()
    };
    let (used, unused, fresh, back) = (song(1), song(2), song(3), song(4));
    std::fs::write(drafts.join("clip-1.draft.json"), format!(r#"{{"music":[{{"file":"{}"}}]}}"#, used.file)).unwrap();
    std::fs::write(drafts.join("clip-1.nrc.json"), &unused.file).unwrap();
    for old in [&used, &unused, &back] {
        age(&old.path);
    }
    assert_eq!(song(4).file, back.file);

    tidy(&library, &drafts);
    assert!(used.path.exists());
    assert!(!unused.path.exists());
    assert!(fresh.path.exists());
    assert!(back.path.exists(), "choosing a file again keeps it");

    age(&fresh.path);
    tidy(&library, &dir.join("no drafts yet"));
    assert!(!fresh.path.exists());
    tidy(&dir.join("nowhere"), &drafts);
}

#[test]
fn an_emoji_is_kept_once_and_only_as_a_real_picture() {
    use base64::Engine;
    let pack = |bytes: &[u8]| base64::engine::general_purpose::STANDARD.encode(bytes);
    let dir = temp_dir("emoji");
    let picture = DynamicImage::ImageRgba8(RgbaImage::from_pixel(16, 16, Rgba([255, 0, 0, 128])));
    let sent = pack(&encoded(&picture, ImageFormat::Png));

    let file = emoji(&dir, &sent).unwrap();
    assert_eq!(emoji(&dir, &sent).unwrap(), file);
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
    assert!(stored(&dir, &file, MediaKind::Picture).is_ok());

    assert!(emoji(&dir, "not base64!").is_err());
    assert_eq!(problem_of(emoji(&dir, &pack(&wav()))).0, "clips.editor.media.not_a_picture");
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
    std::fs::remove_dir_all(dir).unwrap();
}
