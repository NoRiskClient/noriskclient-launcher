use noriskclient_launcher_v3_lib::minecraft::api::cosmetic_api::{parse_wishlist, WishlistCard};
use uuid::Uuid;

const HAT: &str = "0f3c1a2b-9d8e-4f7a-b6c5-d4e3f2a1b0c9";
const WINGS: &str = "26a4fcde-de39-4ff0-8ea1-786582b7d8ee";

#[test]
fn a_wishlist_keeps_the_order_the_player_chose() {
    let ids = parse_wishlist(&format!(r#"["{WINGS}","{HAT}"]"#)).unwrap();
    assert_eq!(ids, vec![Uuid::parse_str(WINGS).unwrap(), Uuid::parse_str(HAT).unwrap()]);
}

#[test]
fn an_item_wished_for_twice_is_shown_once() {
    let ids = parse_wishlist(&format!(r#"["{HAT}","{WINGS}","{HAT}"]"#)).unwrap();
    assert_eq!(ids.len(), 2);
}

#[test]
fn an_empty_wishlist_has_no_items() {
    assert!(parse_wishlist("[]").unwrap().is_empty());
}

#[test]
fn an_unreadable_answer_is_an_error() {
    assert!(parse_wishlist("Wishlist unavailable").is_err());
}

fn shop_page() -> String {
    format!(
        r#"{{"docs":[
            {{"id":"{HAT}","name":"Cap","slug":"cap","category":"cosmetics","type":"HAT","rarity":"RARE","price":500,"priceCents":499,"thumbnailUrl":"/api/v1/payback/shop/thumbs/cap.webp"}},
            {{"id":"{WINGS}","name":"Mizu no Yaiba","category":"cosmetics","type":"ACCESSORIES","rarity":"LEGENDARY","price":1299,"thumbnailUrl":"https://cdn.norisk.gg/thumbs/mizu.webp"}}
        ],"totalPages":1}}"#
    )
}

fn wished() -> Vec<Uuid> {
    vec![Uuid::parse_str(WINGS).unwrap(), Uuid::parse_str(HAT).unwrap()]
}

#[test]
fn wished_items_are_shown_like_shop_cards_in_the_order_the_player_chose() {
    let cards = WishlistCard::from_shop_page(&shop_page(), &wished(), "https://api.norisk.gg").unwrap();
    let names: Vec<&str> = cards.iter().map(|card| card.name.as_str()).collect();
    assert_eq!(names, vec!["Mizu no Yaiba", "Cap"]);
    assert_eq!(cards[1].rarity, "RARE");
    assert_eq!(cards[1].price_cents, 499);
    assert_eq!(cards[1].cosmetic_type.as_deref(), Some("HAT"));
}

#[test]
fn a_shop_picture_given_as_a_path_points_at_the_api() {
    let cards = WishlistCard::from_shop_page(&shop_page(), &wished(), "https://api.norisk.gg").unwrap();
    assert_eq!(cards[1].image.as_deref(), Some("https://api.norisk.gg/api/v1/payback/shop/thumbs/cap.webp"));
    assert_eq!(cards[0].image.as_deref(), Some("https://cdn.norisk.gg/thumbs/mizu.webp"));
}

#[test]
fn a_wished_item_the_shop_no_longer_sells_is_left_out() {
    let gone = Uuid::parse_str("11111111-2222-4333-8444-555555555555").unwrap();
    let cards = WishlistCard::from_shop_page(&shop_page(), &[gone, wished()[1]], "https://api.norisk.gg").unwrap();
    assert_eq!(cards.len(), 1);
}

#[test]
fn a_wished_bundle_is_shown_with_all_its_pieces() {
    let bundle = "dcadb6af-4e08-4225-b38b-074e0b681e60";
    let json = format!(
        r#"{{"docs":[{{"id":"{bundle}","name":"Splash","category":"bundle","type":null,"rarity":"LEGENDARY","price":4200,"thumbnailUrl":null,"bundle":{{"items":["{HAT}","{WINGS}"]}}}}]}}"#
    );
    let wished = vec![Uuid::parse_str(bundle).unwrap()];
    let cards = WishlistCard::from_shop_page(&json, &wished, "https://api.norisk.gg").unwrap();
    assert_eq!(cards[0].pieces, vec![Uuid::parse_str(HAT).unwrap(), Uuid::parse_str(WINGS).unwrap()]);
}

#[test]
fn a_wished_cosmetic_is_its_own_single_piece() {
    let cards = WishlistCard::from_shop_page(&shop_page(), &wished(), "https://api.norisk.gg").unwrap();
    assert_eq!(cards[1].pieces, vec![Uuid::parse_str(HAT).unwrap()]);
}

#[test]
fn a_wished_item_links_to_its_shop_page() {
    let cards = WishlistCard::from_shop_page(&shop_page(), &wished(), "https://api.norisk.gg").unwrap();
    assert_eq!(cards[1].shop_path.as_deref(), Some("/shop/cosmetics/cap"));
}

#[test]
fn a_wished_item_without_a_slug_has_no_shop_link() {
    let cards = WishlistCard::from_shop_page(&shop_page(), &wished(), "https://api.norisk.gg").unwrap();
    assert_eq!(cards[0].shop_path, None);
}

#[test]
fn the_euro_price_is_preferred_and_the_plain_price_is_the_fallback() {
    let cards = WishlistCard::from_shop_page(&shop_page(), &wished(), "https://api.norisk.gg").unwrap();
    assert_eq!(cards[1].price_cents, 499);
    assert_eq!(cards[0].price_cents, 1299);
}
