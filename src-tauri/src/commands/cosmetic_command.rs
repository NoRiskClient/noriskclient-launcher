use crate::commands::request_context::account_ctx;
use crate::error::CommandError;
use crate::minecraft::api::cosmetic_api::{CosmeticApi, WishlistCard};
use crate::minecraft::api::cosmetic_pack_api::{
    local_emote_slugs, resolve_pack_cosmetic as api_resolve_pack_cosmetic,
    resolve_pack_emote as api_resolve_pack_emote, CosmeticAssetUrlsDto, EmoteAssetUrlsDto,
    ResolvedCosmeticDto,
};
use crate::minecraft::api::mc_api::MinecraftApiService;
use crate::minecraft::dto::cosmetic_outfit::{
    CosmeticRealOutfit, CosmeticSettings, CustomTextureSource,
};
use crate::state::state_manager::State;
use log::warn;
use rand::seq::SliceRandom;
use serde::Serialize;
use serde_json::Value;

const PACK_ID: &str = "norisk-prod";
const ZERO_UUID: &str = "00000000-0000-0000-0000-000000000000";

#[tauri::command]
pub async fn get_random_local_emote() -> Result<Option<EmoteAssetUrlsDto>, CommandError> {
    let state = State::get().await?;
    let pack = state
        .cosmetic_pack_manager
        .get_or_load(PACK_ID)
        .await
        .map_err(CommandError::from)?;

    let slug = match local_emote_slugs(PACK_ID, &pack).choose(&mut rand::thread_rng()) {
        Some(s) => s.clone(),
        None => return Ok(None),
    };
    Ok(api_resolve_pack_emote(PACK_ID, &pack, &slug))
}

#[derive(Serialize)]
pub struct EquippedCosmeticsDto {
    pub cosmetics: Vec<ResolvedCosmeticDto>,
    #[serde(rename = "customCapeHash")]
    pub custom_cape_hash: Option<String>,
}

#[tauri::command]
pub async fn get_equipped_cosmetics(
    player_identifier: String,
) -> Result<EquippedCosmeticsDto, CommandError> {
    let ctx = account_ctx(None).await?;
    let uuid = MinecraftApiService::new()
        .resolve_uuid(&player_identifier)
        .await?;
    let state = State::get().await?;

    let real_value = match CosmeticApi::new()
        .get_player_outfit(&ctx.token, &uuid, ctx.is_experimental)
        .await
    {
        Ok(value) => {
            state.content_cache.put_player_outfit(&uuid, &value).await;
            value
        }
        Err(e) => match state.content_cache.get_player_outfit::<Value>(&uuid).await {
            Some(cached) => {
                warn!(
                    "Outfit request for {} failed ({}), serving cached outfit",
                    uuid, e
                );
                cached
            }
            None => return Err(CommandError::from(e)),
        },
    };

    build_equipped_cosmetics(&state, real_value).await
}

#[tauri::command]
pub async fn get_equipped_cosmetics_cached(
    player_identifier: String,
) -> Result<Option<EquippedCosmeticsDto>, CommandError> {
    let uuid = MinecraftApiService::new()
        .resolve_uuid(&player_identifier)
        .await?;
    let state = State::get().await?;
    match state.content_cache.get_player_outfit::<Value>(&uuid).await {
        Some(cached) => Ok(Some(build_equipped_cosmetics(&state, cached).await?)),
        None => Ok(None),
    }
}

async fn build_equipped_cosmetics(
    state: &State,
    real_value: Value,
) -> Result<EquippedCosmeticsDto, CommandError> {
    let real: CosmeticRealOutfit = serde_json::from_value(real_value).unwrap_or_default();

    let settings_by_id = &real.outfit.cosmetic_settings;
    let custom_cape_hash = real.outfit.custom_cape_hash.clone();

    let cosmetic_ids: Vec<String> = settings_by_id
        .keys()
        .filter(|id| id.as_str() != ZERO_UUID && real.owned_cosmetics.contains(id))
        .cloned()
        .collect();

    if cosmetic_ids.is_empty() {
        return Ok(EquippedCosmeticsDto {
            cosmetics: vec![],
            custom_cape_hash,
        });
    }

    let pack = state
        .cosmetic_pack_manager
        .get_or_load(PACK_ID)
        .await
        .map_err(CommandError::from)?;

    let mut cosmetics: Vec<ResolvedCosmeticDto> = Vec::new();
    for id in &cosmetic_ids {
        let settings = settings_by_id.get(id);
        if let Some(mut dto) = api_resolve_pack_cosmetic(PACK_ID, &pack, id, settings).await {
            apply_custom_texture(&mut dto.urls, settings).await;
            cosmetics.push(dto);
        }
    }

    Ok(EquippedCosmeticsDto {
        cosmetics,
        custom_cape_hash,
    })
}

async fn apply_custom_texture(urls: &mut CosmeticAssetUrlsDto, settings: Option<&CosmeticSettings>) {
    if settings.and_then(|s| s.selected_texture.as_ref()).is_some() {
        return;
    }
    if let Some(url) = resolve_custom_skin_url(settings).await {
        urls.texture = url;
    }
}

async fn resolve_custom_skin_url(settings: Option<&CosmeticSettings>) -> Option<String> {
    match settings?.custom_texture.as_ref()? {
        CustomTextureSource::PlayerName { name } => {
            MinecraftApiService::new().skin_url_by_name(name).await
        }
        CustomTextureSource::Url { url } => {
            if url.is_empty() {
                None
            } else {
                Some(url.clone())
            }
        }
        CustomTextureSource::Base64 { data } => {
            if data.is_empty() {
                None
            } else if data.starts_with("data:") {
                Some(data.clone())
            } else {
                Some(format!("data:image/png;base64,{}", data))
            }
        }
        CustomTextureSource::FileHash { hash } => Some(format!(
            "https://cdn.norisk.gg/cosmetic-textures/prod/{}.png",
            hash.to_lowercase()
        )),
    }
}

#[tauri::command(rename_all = "camelCase")]
pub async fn get_wishlist(player_id: String) -> Result<Vec<WishlistEntry>, CommandError> {
    let ctx = account_ctx(None).await?;
    let uuid = MinecraftApiService::new().resolve_uuid(&player_id).await?;
    let api = CosmeticApi::new();
    let wished = api.get_wishlist(&ctx.token, &uuid, ctx.is_experimental).await?;
    let cards = api.get_wishlist_cards(&ctx.token, &wished, ctx.is_experimental).await?;
    if cards.is_empty() {
        return Ok(vec![]);
    }

    let state = State::get().await?;
    let pack = state.cosmetic_pack_manager.get_or_load(PACK_ID).await.map_err(CommandError::from)?;
    let mut entries = Vec::with_capacity(cards.len());
    for card in cards {
        let mut cosmetics = Vec::with_capacity(card.pieces.len());
        for piece in &card.pieces {
            if let Some(cosmetic) = api_resolve_pack_cosmetic(PACK_ID, &pack, &piece.to_string(), None).await {
                cosmetics.push(cosmetic);
            }
        }
        entries.push(WishlistEntry { card, cosmetics });
    }
    Ok(entries)
}

#[derive(Serialize)]
pub struct WishlistEntry {
    #[serde(flatten)]
    card: WishlistCard,
    cosmetics: Vec<ResolvedCosmeticDto>,
}

