use crate::config::{ProjectDirsExt, LAUNCHER_DIRECTORY};
use crate::error::Result;
use crate::integrations::fabric_manifest::{find_conflicts, FabricManifest, ModConflict};
use crate::minecraft::downloads::mod_resolver::{collect_instance_root_mods, resolve_target_mods};
use crate::minecraft::downloads::{switched_off_mods, ModDownloadService};
use crate::minecraft::modloader::ModloaderFactory;
use crate::state::profile_state::{Mod, ModLoader, Profile};
use crate::state::state_manager::State;
use futures::future::join_all;
use log::warn;
use std::path::{Path, PathBuf};

const CONCURRENT_DOWNLOADS: usize = 4;

pub async fn find_in_profile(state: &State, profile: &Profile) -> Result<Vec<ModConflict>> {
    if !matches!(profile.loader, ModLoader::Fabric | ModLoader::Quilt) {
        return Ok(Vec::new());
    }

    let loaded: Vec<(PathBuf, FabricManifest)> = join_all(
        launch_jars(state, profile)
            .await?
            .into_iter()
            .map(|jar| async move { Some((jar.clone(), FabricManifest::read(&jar).await?)) }),
    )
    .await
    .into_iter()
    .flatten()
    .collect();

    let mut manifests: Vec<FabricManifest> =
        loaded.iter().map(|(_, manifest)| manifest.clone()).collect();
    manifests.extend(fabric_loader(state, profile).await);

    let conflicts = find_conflicts(&manifests, &[]);
    if conflicts.is_empty() {
        return Ok(conflicts);
    }
    let nested = join_all(loaded.iter().map(|(jar, manifest)| manifest.read_nested(jar)))
        .await
        .concat();
    Ok(find_conflicts(&manifests, &nested))
}

async fn launch_jars(state: &State, profile: &Profile) -> Result<Vec<PathBuf>> {
    let own_mods: Vec<Mod> = profile
        .mods
        .iter()
        .filter(|entry| entry.targets_game_version(&profile.game_version))
        .cloned()
        .collect();
    if let Err(e) = ModDownloadService::with_concurrency(CONCURRENT_DOWNLOADS)
        .download_mod_list_to_cache(&own_mods)
        .await
    {
        warn!("Checking the mods of a profile without the ones that did not load: {}", e);
    }

    let pack_config = state.norisk_pack_manager.get_config().await;
    let switched_off = switched_off_mods::jar_names(&profile.mods);
    let is_switched_off = |jar: &Path| {
        jar.file_name()
            .is_some_and(|name| switched_off.contains(name.to_string_lossy().as_ref()))
    };
    let mut custom_mods = state.profile_manager.list_custom_mods(profile).await?;
    custom_mods.retain(|jar| !is_switched_off(&jar.path));
    let instance = state.profile_manager.calculate_instance_path_for_profile(profile)?;
    let mut root_mods = collect_instance_root_mods(&instance).await;
    root_mods.retain(|jar| !is_switched_off(jar));
    let (targets, _) = resolve_target_mods(
        profile,
        Some(&pack_config),
        Some(&custom_mods),
        &[],
        &root_mods,
        &profile.game_version,
        profile.loader.as_str(),
        &LAUNCHER_DIRECTORY.meta_dir().join("mod_cache"),
    )
    .await?;
    Ok(targets
        .into_iter()
        .map(|target| target.cache_path)
        .chain(root_mods)
        .collect())
}

async fn fabric_loader(state: &State, profile: &Profile) -> Option<FabricManifest> {
    if profile.loader != ModLoader::Fabric {
        return None;
    }
    let pack_config = state.norisk_pack_manager.get_config().await;
    ModloaderFactory::resolve_loader_version(profile, &profile.game_version, Some(&pack_config))
        .await
        .version
        .map(FabricManifest::fabric_loader)
}
