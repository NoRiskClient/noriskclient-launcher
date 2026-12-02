use base64::Engine;
use noriskclient_launcher_v3_lib::minecraft::dto::minecraft_profile::{MinecraftProfile, ProfileProperty};
use noriskclient_launcher_v3_lib::minecraft::dto::skin_payloads::SkinModelVariant;
use noriskclient_launcher_v3_lib::utils::mc_utils::extract_skin_info_from_profile;

fn profile_with_textures(textures: serde_json::Value) -> MinecraftProfile {
    let mut payload = serde_json::json!({
        "timestamp": 1764500000000_i64, "profileId": "26a4fcdede394ff08ea1786582b7d8ee", "profileName": "Steve"
    });
    for (key, value) in textures.as_object().unwrap() {
        payload[key] = value.clone();
    }
    MinecraftProfile {
        id: "26a4fcdede394ff08ea1786582b7d8ee".to_string(),
        name: "Steve".to_string(),
        properties: vec![ProfileProperty {
            name: "textures".to_string(),
            value: base64::engine::general_purpose::STANDARD.encode(payload.to_string()),
            signature: None,
        }],
    }
}

#[test]
fn a_slim_skin_is_shown_with_slim_arms() {
    let profile = profile_with_textures(serde_json::json!({
        "textures": {"SKIN": {"url": "http://textures.minecraft.net/texture/abc", "metadata": {"model": "slim"}}}
    }));
    let (url, variant, _) = extract_skin_info_from_profile(&profile).unwrap();
    assert_eq!(url, "http://textures.minecraft.net/texture/abc");
    assert_eq!(variant, SkinModelVariant::Slim);
}

#[test]
fn a_skin_without_a_model_has_classic_arms() {
    let profile = profile_with_textures(serde_json::json!({
        "textures": {"SKIN": {"url": "http://textures.minecraft.net/texture/abc"}}
    }));
    let (_, variant, _) = extract_skin_info_from_profile(&profile).unwrap();
    assert_eq!(variant, SkinModelVariant::Classic);
}

#[test]
fn a_profile_without_textures_has_no_skin() {
    let mut profile = profile_with_textures(serde_json::json!({"textures": {}}));
    profile.properties.clear();
    assert!(extract_skin_info_from_profile(&profile).is_err());
}
