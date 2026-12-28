use noriskclient_launcher_v3_lib::minecraft::api::cosmetic_api::parse_account_skins;
use noriskclient_launcher_v3_lib::minecraft::dto::skin_payloads::SkinModelVariant;

const FOX: &str = "0f3c1a2b-9d8e-4f7a-b6c5-d4e3f2a1b0c9";
const BEAR: &str = "26a4fcde-de39-4ff0-8ea1-786582b7d8ee";
const PLACEHOLDER: &str = "00000000-0000-0000-0000-000000000000";

fn saved_skin(name: &str, variant: &str, url: &str) -> serde_json::Value {
    serde_json::json!({"name": name, "skinPayload": {"variant": variant, "url": url}})
}

#[test]
fn skins_saved_in_the_game_are_listed_by_name() {
    let json = serde_json::json!({
        FOX: saved_skin("fox", "slim", "http://textures.minecraft.net/texture/abc"),
        BEAR: saved_skin("Bear", "classic", "https://example.com/bear.png"),
    });
    let skins = parse_account_skins(&json.to_string()).unwrap();
    let shown: Vec<_> = skins.iter().map(|skin| (skin.name.as_str(), &skin.variant)).collect();
    assert_eq!(shown, [("Bear", &SkinModelVariant::Classic), ("fox", &SkinModelVariant::Slim)]);
}

#[test]
fn the_placeholder_for_the_current_skin_is_left_out() {
    let json = serde_json::json!({PLACEHOLDER: saved_skin("Skin #1", "classic", "dummy")});
    assert!(parse_account_skins(&json.to_string()).unwrap().is_empty());
}

#[test]
fn an_account_without_saved_skins_has_none() {
    assert!(parse_account_skins("{}").unwrap().is_empty());
}
