use crate::error::{AppError, Result};
use crate::minecraft::downloads::copied_mods;
use crate::utils::mod_config::read_mod_ids;
use crate::utils::profile_utils::{ContentType, LoadItemsParams, LocalContentItem, LocalContentLoader};
use log::warn;
use std::path::Path;
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalMod {
    pub path: String,
    pub file_name: String,
    pub ids: Vec<String>,
}

pub async fn switched_on(profile_id: Uuid) -> Result<Vec<LocalMod>> {
    let items = LocalContentLoader::load_items(LoadItemsParams {
        profile_id,
        content_type: ContentType::Mod,
        calculate_hashes: false,
        fetch_modrinth_data: false,
        cache_behaviour: Default::default(),
    })
    .await?;
    tokio::task::spawn_blocking(move || from_items(items))
        .await
        .map_err(|e| AppError::Other(format!("Could not read the local mods: {e}")))
}

pub fn from_items(items: Vec<LocalContentItem>) -> Vec<LocalMod> {
    items
        .into_iter()
        .filter(|item| item.id.is_none() && !item.is_disabled && !is_copied_by_launcher(item))
        .map(|item| {
            let ids = read_mod_ids(Path::new(&item.path_str)).unwrap_or_else(|e| {
                warn!("Could not read the mod ids of {}: {}", item.path_str, e);
                Vec::new()
            });
            LocalMod { path: item.path_str, file_name: item.filename, ids }
        })
        .collect()
}

fn is_copied_by_launcher(item: &LocalContentItem) -> bool {
    Path::new(&item.path_str).parent().is_some_and(|dir| copied_mods::names(dir).contains(&item.filename))
}
