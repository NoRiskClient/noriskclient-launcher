use base64::{engine::general_purpose::STANDARD as BASE64, Engine};
use image::codecs::png::{CompressionType, FilterType, PngEncoder};
use noriskclient_launcher_v3_lib::state::active_skin_state::{ActiveSkin, ActiveSkinManager};
use noriskclient_launcher_v3_lib::state::skin_state::MinecraftSkin;

#[tokio::test]
async fn a_file_with_invalid_utf8_still_gives_back_the_skins_in_it() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("active_skins.json");
    let uuid = "069a79f444e94726a5befca90e38aaf5";
    let saved = serde_json::json!({
        "skins": { uuid: { "uuid": uuid, "base64_data": "c2tpbg==", "variant": "slim", "source": "caf?" } }
    });
    let bytes: Vec<u8> = saved
        .to_string()
        .bytes()
        .map(|byte| if byte == b'?' { 0xE9 } else { byte })
        .collect();
    std::fs::write(&path, bytes).unwrap();

    let skin = ActiveSkinManager::new(path).unwrap().get(uuid).await;

    assert_eq!(skin.expect("the saved skin must be loaded").base64_data, "c2tpbg==");
}

fn png(pixel: impl Fn(u32, u32) -> [u8; 4], compression: CompressionType) -> String {
    let picture = image::RgbaImage::from_fn(64, 64, |x, y| image::Rgba(pixel(x, y)));
    let mut bytes = Vec::new();
    picture
        .write_with_encoder(PngEncoder::new_with_quality(&mut bytes, compression, FilterType::Sub))
        .unwrap();
    BASE64.encode(bytes)
}

fn saved_skin(id: &str, base64_data: &str, variant: &str) -> MinecraftSkin {
    serde_json::from_value(serde_json::json!({
        "id": id, "name": id, "base64_data": base64_data, "variant": variant
    }))
    .unwrap()
}

fn worn(base64_data: &str, variant: &str) -> ActiveSkin {
    serde_json::from_value(serde_json::json!({
        "uuid": "069a79f444e94726a5befca90e38aaf5", "base64_data": base64_data, "variant": variant
    }))
    .unwrap()
}

#[test]
fn the_worn_skin_is_found_even_when_mojang_packed_the_picture_differently() {
    let picture = |x: u32, y: u32| [x as u8, y as u8, 7, 255];
    let (saved, from_mojang) = (png(picture, CompressionType::Fast), png(picture, CompressionType::Best));
    assert_ne!(saved, from_mojang);

    let skins = [saved_skin("mine", &saved, "classic"), saved_skin("other", &png(|_, _| [9; 4], CompressionType::Fast), "classic")];

    assert_eq!(worn(&from_mojang, "classic").matching_ids(&skins), ["mine"]);
}

#[test]
fn colours_of_invisible_pixels_do_not_matter() {
    let saved = png(|x, _| if x < 32 { [200, 10, 10, 0] } else { [1, 2, 3, 255] }, CompressionType::Fast);
    let worn_picture = png(|x, _| if x < 32 { [0; 4] } else { [1, 2, 3, 255] }, CompressionType::Fast);

    assert_eq!(worn(&worn_picture, "slim").matching_ids(&[saved_skin("mine", &saved, "slim")]), ["mine"]);
}

#[test]
fn the_same_picture_with_other_arms_is_not_worn() {
    let picture = png(|x, y| [x as u8, y as u8, 7, 255], CompressionType::Fast);

    assert!(worn(&picture, "slim").matching_ids(&[saved_skin("mine", &picture, "classic")]).is_empty());
}

#[test]
fn unreadable_pictures_never_match() {
    assert!(worn("c2tpbg==", "slim").matching_ids(&[saved_skin("mine", "c2tpbg==", "slim")]).is_empty());
}
