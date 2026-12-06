use crate::commands::request_context::AccountCtx;
use crate::minecraft::api::core_api::CoreApi;
use crate::state::content_cache_state::{ContentCacheManager, TTL_PLAYER_NAME_MS};
use log::warn;
use std::collections::HashMap;
use std::future::Future;
use uuid::Uuid;

pub trait PlayerNameLookup {
    fn lookup(&self, uuids: &[Uuid]) -> impl Future<Output = Option<Vec<(Uuid, String)>>> + Send;
}

pub async fn resolve_player_names(
    cache: &ContentCacheManager,
    uuids: &[Uuid],
    lookup: &impl PlayerNameLookup,
) -> HashMap<Uuid, String> {
    let mut wanted = uuids.to_vec();
    wanted.sort();
    wanted.dedup();

    let cached = cache.get_player_names(&wanted).await;
    let mut names: HashMap<Uuid, String> = cached
        .iter()
        .filter_map(|(uuid, entry)| entry.data.clone().map(|name| (*uuid, name)))
        .collect();

    let outdated: Vec<Uuid> = wanted
        .into_iter()
        .filter(|uuid| cached.get(uuid).is_none_or(|entry| !entry.is_fresh()))
        .collect();
    if outdated.is_empty() {
        return names;
    }

    if let Some(found) = lookup.lookup(&outdated).await {
        cache.put_player_names(&found, TTL_PLAYER_NAME_MS).await;
        names.extend(found);
    }
    names
}

pub struct NoRiskPlayerNames<'a> {
    pub ctx: &'a AccountCtx,
    pub requester: Uuid,
}

impl PlayerNameLookup for NoRiskPlayerNames<'_> {
    async fn lookup(&self, uuids: &[Uuid]) -> Option<Vec<(Uuid, String)>> {
        let core = CoreApi::new();
        let online = match core
            .get_minimal_users(
                &self.ctx.token,
                uuids,
                &self.requester,
                self.ctx.is_experimental,
            )
            .await
        {
            Ok(users) => users,
            Err(e) => {
                warn!("[PlayerNames] Name lookup unreachable: {}", e);
                return None;
            }
        };

        let mut names: Vec<(Uuid, String)> = online
            .into_iter()
            .map(|user| (user.uuid, user.ign))
            .collect();
        let offline: Vec<Uuid> = uuids
            .iter()
            .copied()
            .filter(|uuid| names.iter().all(|(known, _)| known != uuid))
            .collect();
        let lookups = offline.iter().map(|uuid| {
            core.get_minimal_user_info(
                &self.ctx.token,
                uuid,
                &self.requester,
                self.ctx.is_experimental,
            )
        });
        names.extend(
            futures::future::join_all(lookups)
                .await
                .into_iter()
                .filter_map(|user| user.ok())
                .map(|user| (user.uuid, user.ign)),
        );
        Some(names)
    }
}
