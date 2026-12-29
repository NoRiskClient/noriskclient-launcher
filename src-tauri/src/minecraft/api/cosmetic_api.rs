use crate::{
    error::Result,
    minecraft::dto::skin_payloads::SkinModelVariant,
    utils::http_client::{nrc_get, nrc_post},
};
use log::trace;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Serialize)]
struct SkinAnnounceRequest<'a> {
    variant: &'a str,
    url: &'a str,
}

pub fn parse_wishlist(json: &str) -> serde_json::Result<Vec<Uuid>> {
    let ids: Vec<Uuid> = serde_json::from_str(json)?;
    let mut seen = std::collections::HashSet::new();
    Ok(ids.into_iter().filter(|id| seen.insert(*id)).collect())
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SavedSkin {
    name: String,
    skin_payload: SavedSkinPayload,
}

#[derive(Deserialize)]
struct SavedSkinPayload {
    variant: SkinModelVariant,
    url: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AccountSkin {
    pub id: Uuid,
    pub name: String,
    pub variant: SkinModelVariant,
    pub url: String,
}

pub fn parse_account_skins(json: &str) -> serde_json::Result<Vec<AccountSkin>> {
    let saved: std::collections::HashMap<Uuid, SavedSkin> = serde_json::from_str(json)?;
    let mut skins: Vec<AccountSkin> = saved
        .into_iter()
        .filter(|(_, skin)| skin.skin_payload.url.starts_with("http"))
        .map(|(id, skin)| AccountSkin {
            id,
            name: skin.name,
            variant: skin.skin_payload.variant,
            url: skin.skin_payload.url,
        })
        .collect();
    skins.sort_by_cached_key(|skin| (skin.name.to_lowercase(), skin.id));
    Ok(skins)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ShopProduct {
    id: Uuid,
    name: String,
    #[serde(default)]
    slug: Option<String>,
    #[serde(default)]
    category: Option<String>,
    #[serde(rename = "type", default)]
    cosmetic_type: Option<String>,
    #[serde(default)]
    rarity: Option<String>,
    #[serde(default)]
    price: i64,
    #[serde(default)]
    price_cents: Option<i64>,
    #[serde(default)]
    thumbnail_url: Option<String>,
    #[serde(default)]
    bundle: Option<ShopBundle>,
}

#[derive(Deserialize)]
struct ShopBundle {
    #[serde(default)]
    items: Vec<Uuid>,
}

#[derive(Deserialize)]
struct ShopProductPage {
    docs: Vec<ShopProduct>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WishlistCard {
    pub id: Uuid,
    pub name: String,
    pub cosmetic_type: Option<String>,
    pub rarity: String,
    pub price_cents: i64,
    pub image: Option<String>,
    pub pieces: Vec<Uuid>,
    pub shop_path: Option<String>,
}

impl WishlistCard {
    pub fn from_shop_page(json: &str, wished: &[Uuid], api_origin: &str) -> serde_json::Result<Vec<Self>> {
        let page: ShopProductPage = serde_json::from_str(json)?;
        let mut products: std::collections::HashMap<Uuid, ShopProduct> =
            page.docs.into_iter().map(|product| (product.id, product)).collect();
        Ok(wished
            .iter()
            .filter_map(|id| products.remove(id))
            .map(|product| Self {
                pieces: match product.bundle {
                    Some(bundle) if !bundle.items.is_empty() => bundle.items,
                    _ => vec![product.id],
                },
                shop_path: product.slug.map(|slug| match product.category {
                    Some(category) => format!("/shop/{category}/{slug}"),
                    None => format!("/shop/{slug}"),
                }),
                id: product.id,
                name: product.name,
                cosmetic_type: product.cosmetic_type,
                rarity: product.rarity.unwrap_or_else(|| "COMMON".to_string()),
                price_cents: product.price_cents.unwrap_or(product.price),
                image: product.thumbnail_url.map(|url| {
                    if url.starts_with("http://") || url.starts_with("https://") {
                        url
                    } else {
                        format!("{}{}", api_origin.trim_end_matches('/'), url)
                    }
                }),
            })
            .collect())
    }
}

pub struct CosmeticApi;

impl CosmeticApi {
    pub fn new() -> Self {
        Self
    }

    fn get_api_base(is_experimental: bool) -> String {
        crate::utils::api_base::api_url(is_experimental, "cosmetics")
    }

    pub async fn announce_skin(
        &self,
        norisk_token: &str,
        skin_url: &str,
        skin_variant: &str,
        is_experimental: bool,
    ) -> Result<()> {
        let url = format!("{}/user/skin/announce", Self::get_api_base(is_experimental));
        trace!("[Cosmetic API announce_skin] URL: {} variant: {}", url, skin_variant);

        nrc_post(&url)
            .bearer(norisk_token)
            .json_body(&SkinAnnounceRequest { variant: skin_variant, url: skin_url })
            .send("Announce skin")
            .await?;

        Ok(())
    }

    pub async fn get_account_skins(
        &self,
        norisk_token: &str,
        account_uuid: &Uuid,
        is_experimental: bool,
    ) -> Result<Vec<AccountSkin>> {
        let url = format!("{}/user/skins", Self::get_api_base(is_experimental));
        trace!("[Cosmetic API get_account_skins] URL: {}", url);

        let json = nrc_get(&url)
            .bearer(norisk_token)
            .query(&[("uuid", account_uuid)])
            .text("Account skins")
            .await?;
        Ok(parse_account_skins(&json)?)
    }

    pub async fn get_player_outfit(
        &self,
        norisk_token: &str,
        player_uuid: &Uuid,
        is_experimental: bool,
    ) -> Result<serde_json::Value> {
        let url = format!("{}/user/{}/outfit", Self::get_api_base(is_experimental), player_uuid);
        trace!("[Cosmetic API get_player_outfit] URL: {}", url);

        nrc_get(&url)
            .bearer(norisk_token)
            .json::<serde_json::Value>("Player outfit")
            .await
    }

    pub async fn get_wishlist(
        &self,
        norisk_token: &str,
        player_uuid: &Uuid,
        is_experimental: bool,
    ) -> Result<Vec<Uuid>> {
        let url = format!("{}/user/{}/wishlist", Self::get_api_base(is_experimental), player_uuid);
        trace!("[Cosmetic API get_wishlist] URL: {}", url);

        let json = nrc_get(&url).bearer(norisk_token).text("Player wishlist").await?;
        Ok(parse_wishlist(&json)?)
    }

    pub async fn get_wishlist_cards(
        &self,
        norisk_token: &str,
        wished: &[Uuid],
        is_experimental: bool,
    ) -> Result<Vec<WishlistCard>> {
        if wished.is_empty() {
            return Ok(vec![]);
        }
        let base = Self::get_api_base(is_experimental);
        let ids: Vec<(&str, String)> = wished.iter().map(|id| ("id", id.to_string())).collect();
        let json = nrc_get(&format!("{}/shop/products", base))
            .bearer(norisk_token)
            .query(&ids)
            .text("Wishlist shop products")
            .await?;
        let origin = base.split("/api/").next().unwrap_or(&base).to_string();
        Ok(WishlistCard::from_shop_page(&json, wished, &origin)?)
    }
}

impl Default for CosmeticApi {
    fn default() -> Self {
        Self::new()
    }
}
