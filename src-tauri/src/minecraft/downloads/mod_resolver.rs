use crate::error::Result;
use crate::integrations::fabric_manifest::is_newer_version;
use crate::integrations::norisk_packs::{self, NoriskModSourceDefinition, NoriskModpacksConfig};
use crate::minecraft::downloads::duplicate_mods::{find_older_copies, find_shadowed};
use crate::minecraft::downloads::profile_mod_links::{link_cached_mods, profile_links_dir};
use crate::minecraft::launch::version::compare_versions;
use crate::state::profile_state::{
    self, CustomModInfo, Mod, ModLoader, ModSource, NoriskModIdentifier, Profile,
};
use crate::utils::download_utils::DownloadUtils;
use crate::utils::dropped_content::{self, DroppedKind};
use crate::utils::mod_config::read_mod_ids;
use crate::utils::world_archive::contains_world;
use async_zip::tokio::read::seek::ZipFileReader;
use log::{debug, info, trace, warn};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use uuid::Uuid;
use crate::config::{ProjectDirsExt, LAUNCHER_DIRECTORY};
use tokio::fs;

// --- Struct for resolved mods ---
#[derive(Debug, Clone)]
pub struct TargetMod {
    // Make fields public so mod_downloader can access them
    pub filename: String,
    pub cache_path: PathBuf,
    pub sha1: Option<String>, // Known SHA1 from Modrinth/CurseForge (None for Maven/URL/local)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ModResolutionStatus {
    #[default]
    Unknown,
    Included,
    Overridden,
    UserDisabled,
    NoCompatibleVersion,
    GameVersionMismatch,
    LoaderMismatch,
    NoAssociatedLoader,
    UnsupportedSource,
    FilenameUnresolved,
    BlockedByProjectId,
    BlockedByFilename,
    MissingFromCache,
    ManagedElsewhere,
    NotDelivered,
    PackResolveFailed,
}

impl ModResolutionStatus {
    pub fn as_wire(self) -> &'static str {
        match self {
            Self::Unknown => "unknown",
            Self::Included => "included",
            Self::Overridden => "overridden",
            Self::UserDisabled => "user_disabled",
            Self::NoCompatibleVersion => "no_compatible_version",
            Self::GameVersionMismatch => "game_version_mismatch",
            Self::LoaderMismatch => "loader_mismatch",
            Self::NoAssociatedLoader => "no_associated_loader",
            Self::UnsupportedSource => "unsupported_source",
            Self::FilenameUnresolved => "filename_unresolved",
            Self::BlockedByProjectId => "blocked_by_project_id",
            Self::BlockedByFilename => "blocked_by_filename",
            Self::MissingFromCache => "missing_from_cache",
            Self::ManagedElsewhere => "managed_elsewhere",
            Self::NotDelivered => "not_delivered",
            Self::PackResolveFailed => "pack_resolve_failed",
        }
    }

    pub fn in_launch_set(self) -> Option<bool> {
        match self {
            Self::Unknown | Self::ManagedElsewhere => None,
            Self::Included | Self::Overridden => Some(true),
            _ => Some(false),
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct ModOutcome {
    pub status: ModResolutionStatus,
    pub canonical_key: Option<String>,
    pub filename: Option<String>,
    pub version: Option<String>,
    pub overridden_by: Option<String>,
    pub jar_loaders: Vec<ModLoader>,
}

impl ModOutcome {
    pub fn skipped(status: ModResolutionStatus) -> Self {
        Self {
            status,
            ..Default::default()
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct ModResolutionReport {
    minecraft_version: String,
    loader: String,
    pack_resolve_failed: bool,
    pack: HashMap<String, ModOutcome>,
    profile: HashMap<Uuid, ModOutcome>,
}

impl ModResolutionReport {
    fn new(minecraft_version: &str, loader: &str) -> Self {
        Self {
            minecraft_version: minecraft_version.to_string(),
            loader: loader.to_string(),
            ..Default::default()
        }
    }

    pub fn matches(&self, minecraft_version: &str, loader: &str) -> bool {
        self.minecraft_version == minecraft_version && self.loader == loader
    }

    pub fn pack_resolve_failed(&self) -> bool {
        self.pack_resolve_failed
    }

    pub fn pack_mod(&self, id: &str) -> Option<&ModOutcome> {
        self.pack.get(id)
    }

    pub fn profile_mod(&self, id: &Uuid) -> Option<&ModOutcome> {
        self.profile.get(id)
    }

    pub fn jar_loaders(&self) -> HashMap<Uuid, Vec<ModLoader>> {
        self.profile
            .iter()
            .filter(|(_, outcome)| !outcome.jar_loaders.is_empty())
            .map(|(id, outcome)| (*id, outcome.jar_loaders.clone()))
            .collect()
    }

    pub fn missing_pack_mods(&self) -> Vec<String> {
        missing_pack_mods(&self.pack)
    }

    fn outcomes_mut(&mut self) -> impl Iterator<Item = &mut ModOutcome> {
        self.pack.values_mut().chain(self.profile.values_mut())
    }

    fn resolve_overrides(&mut self, final_mods: &HashMap<String, TargetMod>) {
        for outcome in self.outcomes_mut() {
            if outcome.status != ModResolutionStatus::Included {
                continue;
            }
            let winner = outcome
                .canonical_key
                .as_ref()
                .and_then(|key| final_mods.get(key))
                .filter(|winner| Some(&winner.filename) != outcome.filename.as_ref());
            if let Some(winner) = winner {
                outcome.status = ModResolutionStatus::Overridden;
                outcome.overridden_by = Some(winner.filename.clone());
                outcome.version = None;
            }
        }
    }

    fn included_keys<'a>(&self, mods: impl IntoIterator<Item = &'a Mod>) -> HashSet<String> {
        mods.into_iter()
            .filter_map(|entry| self.profile.get(&entry.id))
            .filter(|outcome| outcome.status == ModResolutionStatus::Included)
            .filter_map(|outcome| outcome.canonical_key.clone())
            .collect()
    }

    fn mark_shadowed(&mut self, winner_by_key: &HashMap<String, String>) {
        for outcome in self.outcomes_mut() {
            let winner = outcome.canonical_key.as_ref().and_then(|key| winner_by_key.get(key));
            if let Some(winner) = winner {
                outcome.status = ModResolutionStatus::Overridden;
                outcome.overridden_by = Some(winner.clone());
            }
        }
    }

    pub fn mark_all_undelivered(&mut self) {
        for outcome in self.outcomes_mut() {
            if outcome.status.in_launch_set() == Some(true) {
                outcome.status = ModResolutionStatus::NotDelivered;
            }
        }
    }
}

fn plain_mod_id(id: &str) -> String {
    id.chars().filter(char::is_ascii_alphanumeric).collect::<String>().to_ascii_lowercase()
}

fn own_jars_by_mod_id(jars: Vec<PathBuf>) -> HashMap<String, String> {
    jars.iter()
        .flat_map(|jar| {
            let filename = jar.file_name().unwrap_or_default().to_string_lossy().into_owned();
            read_mod_ids(jar)
                .unwrap_or_default()
                .into_iter()
                .map(move |id| (plain_mod_id(&id), filename.clone()))
        })
        .collect()
}

pub fn missing_pack_mods(pack: &HashMap<String, ModOutcome>) -> Vec<String> {
    let mut missing: Vec<String> = pack
        .iter()
        .filter(|(_, outcome)| outcome.status == ModResolutionStatus::MissingFromCache)
        .map(|(id, _)| id.clone())
        .collect();
    missing.sort();
    missing
}

pub async fn mark_replaced_pack_mods(
    pack: &mut HashMap<String, ModOutcome>,
    final_mods: &HashMap<String, TargetMod>,
    loose_jars: &[PathBuf],
) -> Result<()> {
    let missing = |outcome: &ModOutcome| outcome.status == ModResolutionStatus::MissingFromCache;
    if !pack.values().any(missing) {
        return Ok(());
    }
    let pack_keys: HashSet<&String> = pack
        .values()
        .filter(|outcome| outcome.status == ModResolutionStatus::Included)
        .filter_map(|outcome| outcome.canonical_key.as_ref())
        .collect();
    let own_jars = final_mods
        .iter()
        .filter(|(key, _)| !pack_keys.contains(key))
        .map(|(_, target)| target.cache_path.clone())
        .chain(loose_jars.iter().cloned())
        .collect();
    let own_jars = tokio::task::spawn_blocking(move || own_jars_by_mod_id(own_jars)).await?;

    for (id, outcome) in pack.iter_mut().filter(|(_, outcome)| missing(outcome)) {
        let same_project = outcome
            .canonical_key
            .as_ref()
            .and_then(|key| final_mods.get(key))
            .map(|target| target.filename.clone());
        if let Some(winner) = same_project.or_else(|| own_jars.get(&plain_mod_id(id)).cloned()) {
            info!("Pack mod '{}' is not in the cache, '{}' replaces it", id, winner);
            outcome.status = ModResolutionStatus::Overridden;
            outcome.overridden_by = Some(winner);
            outcome.version = None;
        }
    }
    Ok(())
}

async fn is_filename_blocked_by_config(filename: &str, enable_blocked_mods_check: bool) -> bool {
    if !enable_blocked_mods_check {
        return false; // Skip blocking if no NoRisk pack is selected
    }
    
    match crate::commands::blocked_mods_commands::is_filename_blocked(filename.to_string()).await {
        Ok(is_blocked) => {
            if is_blocked {
                info!("Filename '{}' is blocked by the blocked mods configuration", filename);
            }
            is_blocked
        }
        Err(e) => {
            warn!("Failed to check if filename '{}' is blocked: {:?}. Allowing by default.", filename, e);
            false // Default to allowing if check fails
        }
    }
}

async fn is_modrinth_project_id_blocked_by_config(project_id: &str, enable_blocked_mods_check: bool) -> bool {
    if !enable_blocked_mods_check {
        return false; // Skip blocking if no NoRisk pack is selected
    }
    
    match crate::commands::blocked_mods_commands::is_modrinth_project_id_blocked(project_id.to_string()).await {
        Ok(is_blocked) => {
            if is_blocked {
                info!("Modrinth project ID '{}' is blocked by the blocked mods configuration", project_id);
            }
            is_blocked
        }
        Err(e) => {
            warn!("Failed to check if Modrinth project ID '{}' is blocked: {:?}. Allowing by default.", project_id, e);
            false // Default to allowing if check fails
        }
    }
}

// --- Helper: Get Canonical Key ---
fn get_canonical_key(source: &NoriskModSourceDefinition, mod_id: &str) -> Option<String> {
    match source {
        NoriskModSourceDefinition::Modrinth { project_id, .. } => {
            Some(format!("modrinth:{}", project_id))
        }
        NoriskModSourceDefinition::Url { .. } => Some(format!("url:{}", mod_id)),
        NoriskModSourceDefinition::Maven {
            group_id,
            artifact_id,
            ..
        } => Some(format!("maven:{}:{}", group_id, artifact_id)),
    }
}

fn get_canonical_key_profile(source: &ModSource) -> Option<String> {
    match source {
        ModSource::Modrinth { project_id, .. } => Some(format!("modrinth:{}", project_id)),
        ModSource::CurseForge { project_id, .. } => Some(format!("curseforge:{}", project_id)),
        ModSource::Url { url, .. } => Some(format!("url:{}", url)),
        ModSource::Maven { coordinates, .. } => Some(format!("maven:{}", coordinates)),
        _ => None,
    }
}

fn get_sha1_from_source(source: &ModSource) -> Option<String> {
    match source {
        ModSource::Modrinth { file_hash_sha1, .. } => file_hash_sha1.clone(),
        ModSource::CurseForge { file_hash_sha1, .. } => file_hash_sha1.clone(),
        _ => None,
    }
}

// --- Unified helper function to add a mod to final_mods with all necessary checks ---
#[must_use]
async fn try_add_mod_to_final_list(
    canonical_key: String,
    filename: String,
    mod_cache_dir: &PathBuf,
    final_mods: &mut HashMap<String, TargetMod>,
    mod_type_str: &str,
    mod_name: &str,
    project_id: Option<&str>, // Only for Modrinth mods
    enable_blocked_mods_check: bool,
    sha1: Option<String>, // Known SHA1 hash (Modrinth/CurseForge)
) -> ModResolutionStatus {
    // 1. Check Modrinth Project ID if applicable
    if let Some(pid) = project_id {
        if is_modrinth_project_id_blocked_by_config(pid, enable_blocked_mods_check).await {
            info!(
                "Skipping {} mod '{}' (project ID: {}) because project ID is blocked by configuration",
                mod_type_str, mod_name, pid
            );
            return ModResolutionStatus::BlockedByProjectId;
        }
    }

    // 2. Check filename
    if is_filename_blocked_by_config(&filename, enable_blocked_mods_check).await {
        info!(
            "Skipping {} mod '{}' because filename '{}' is blocked by configuration",
            mod_type_str, mod_name, filename
        );
        return ModResolutionStatus::BlockedByFilename;
    }

    // 3. Check if file exists in cache
    let cache_path = mod_cache_dir.join(&filename);
    if !cache_path.exists() || DownloadUtils::is_broken_jar(&cache_path, &cache_path).await {
        warn!(
            "{} mod '{}' not found or damaged in cache at: {:?}. Skipping.",
            mod_type_str, filename, cache_path
        );
        return ModResolutionStatus::MissingFromCache;
    }

    // 4. Add to final mods
    if final_mods.contains_key(&canonical_key) {
        info!(
            "Overriding pack {} mod with key '{}' with version: {}",
            mod_type_str, canonical_key, filename
        );
    } else {
        trace!(
            "Adding {} mod to list: {}",
            mod_type_str, filename
        );
    }
    
    final_mods.insert(
        canonical_key,
        TargetMod {
            filename,
            cache_path,
            sha1,
        },
    );

    ModResolutionStatus::Included
}

pub async fn resolve_pack_entry(
    mod_entry: &norisk_packs::NoriskModEntryDefinition,
    pack_id: &str,
    profile: &Profile,
    minecraft_version: &str,
    loader_str: &str,
    mod_cache_dir: &PathBuf,
    final_mods: &mut HashMap<String, TargetMod>,
    enable_blocked_mods_check: bool,
) -> ModOutcome {
    let mod_name = mod_entry.display_name.as_deref().unwrap_or(&mod_entry.id);

    match ModLoader::from_str(loader_str) {
        Ok(loader_enum) => {
            let identifier = NoriskModIdentifier {
                pack_id: pack_id.to_string(),
                mod_id: mod_entry.id.clone(),
                game_version: minecraft_version.to_string(),
                loader: loader_enum,
            };

            if profile.disabled_norisk_mods_detailed.contains(&identifier) {
                info!(
                    "Skipping pack mod '{}' (ID: {}) because it is disabled for profile '{}' context (MC: {}, Loader: {:?})",
                    mod_name, mod_entry.id, profile.name, minecraft_version, loader_enum
                );
                return ModOutcome::skipped(ModResolutionStatus::UserDisabled);
            }
        }
        Err(_) => {
            warn!("Invalid loader string '{}' during disabled check for pack mod '{}'. Cannot check disabled status.", loader_str, mod_entry.id);
        }
    }

    let target = match mod_entry
        .compatibility
        .get(minecraft_version)
        .and_then(|l| l.get(loader_str))
    {
        Some(target) => target,
        None => {
            warn!(
                "Pack mod '{}' (ID: {}) has no compatibility entry for {} / {}. Not launched.",
                mod_name, mod_entry.id, minecraft_version, loader_str
            );
            return ModOutcome::skipped(ModResolutionStatus::NoCompatibleVersion);
        }
    };

    let (mod_type_str, project_id, effective_source) = match &mod_entry.source {
        NoriskModSourceDefinition::Modrinth { project_id, .. } => (
            "pack Modrinth",
            Some(project_id.as_str()),
            target.source.as_ref().unwrap_or(&mod_entry.source),
        ),
        NoriskModSourceDefinition::Url { .. } => ("pack URL", None, &mod_entry.source),
        NoriskModSourceDefinition::Maven { .. } => (
            "pack Maven",
            None,
            target.source.as_ref().unwrap_or(&mod_entry.source),
        ),
    };

    let mut outcome = ModOutcome {
        version: match effective_source {
            NoriskModSourceDefinition::Maven { .. } => Some(target.identifier.clone()),
            _ => None,
        },
        ..Default::default()
    };

    let canonical_key = match get_canonical_key(effective_source, &mod_entry.id) {
        Some(key) => key,
        None => {
            warn!(
                "Could not build canonical key for pack mod '{}' (ID: {}). Skipping.",
                mod_name, mod_entry.id
            );
            outcome.status = ModResolutionStatus::UnsupportedSource;
            return outcome;
        }
    };
    outcome.canonical_key = Some(canonical_key.clone());

    let filename =
        match norisk_packs::get_norisk_pack_mod_filename(effective_source, target, &mod_entry.id) {
            Ok(filename) => filename,
            Err(e) => {
                warn!(
                    "Could not determine filename for {} mod '{}' (ID: {}): {}. Skipping.",
                    mod_type_str, mod_name, mod_entry.id, e
                );
                outcome.status = ModResolutionStatus::FilenameUnresolved;
                return outcome;
            }
        };
    outcome.filename = Some(filename.clone());

    outcome.status = try_add_mod_to_final_list(
        canonical_key,
        filename,
        mod_cache_dir,
        final_mods,
        mod_type_str,
        mod_name,
        project_id,
        enable_blocked_mods_check,
        None,
    )
    .await;

    outcome
}

pub async fn resolve_profile_mod(
    mod_info: &Mod,
    accepted_loaders: &[ModLoader],
    minecraft_version: &str,
    mod_cache_dir: &PathBuf,
    final_mods: &mut HashMap<String, TargetMod>,
    enable_blocked_mods_check: bool,
) -> ModOutcome {
    let mod_id_string = mod_info.id.to_string();
    let mod_name = mod_info.display_name.as_deref().unwrap_or(&mod_id_string);

    if !mod_info.enabled {
        debug!("Skipping disabled profile mod: {}", mod_name);
        return ModOutcome::skipped(ModResolutionStatus::UserDisabled);
    }

    if !mod_info.targets_game_version(minecraft_version) {
        debug!(
            "Skipping profile mod '{}' (intended for MC {:?}, force={:?}) because target version is {}",
            mod_name, mod_info.game_versions, mod_info.force_include_versions, minecraft_version
        );
        return ModOutcome::skipped(ModResolutionStatus::GameVersionMismatch);
    }

    let supported = accepted_loaders
        .iter()
        .filter_map(|loader| mod_info.supports_loader(*loader))
        .reduce(|any, supports| any || supports);
    let mut loader_skip = match supported {
        Some(true) => None,
        Some(false) => Some(ModResolutionStatus::LoaderMismatch),
        None => Some(ModResolutionStatus::NoAssociatedLoader),
    };

    let (mod_type_str, project_id) = match &mod_info.source {
        ModSource::Modrinth { project_id, .. } => ("profile Modrinth", Some(project_id.as_str())),
        ModSource::CurseForge { project_id, .. } => {
            ("profile CurseForge", Some(project_id.as_str()))
        }
        ModSource::Url { .. } => ("profile URL", None),
        ModSource::Maven { .. } => ("profile Maven", None),
        ModSource::Local { .. } | ModSource::Embedded { .. } => {
            debug!(
                "Ignoring profile mod of type {:?} during resolution.",
                mod_info.source.clone()
            );
            return ModOutcome::skipped(ModResolutionStatus::ManagedElsewhere);
        }
    };

    let mut outcome = ModOutcome::default();

    let canonical_key = match get_canonical_key_profile(&mod_info.source) {
        Some(key) => key,
        None => {
            warn!(
                "Could not get canonical key for profile mod: {:?}",
                mod_info.source
            );
            outcome.status = ModResolutionStatus::UnsupportedSource;
            return outcome;
        }
    };
    outcome.canonical_key = Some(canonical_key.clone());

    let filename = match profile_state::get_profile_mod_filename(&mod_info.source) {
        Ok(filename) => filename,
        Err(e) => {
            if let Some(status) = loader_skip {
                return ModOutcome::skipped(status);
            }
            warn!(
                "Could not determine filename for profile mod '{}': {}. Skipping.",
                mod_name, e
            );
            outcome.status = ModResolutionStatus::FilenameUnresolved;
            return outcome;
        }
    };
    outcome.filename = Some(filename.clone());

    if is_zip_without_mod(&mod_cache_dir.join(&filename)).await {
        info!("Skipping profile mod '{}': {} is not a mod", mod_name, filename);
        outcome.status = ModResolutionStatus::UnsupportedSource;
        return outcome;
    }

    if loader_skip.is_some() && mod_info.known_mod_loaders().is_none() {
        let found = jar_loaders(&mod_cache_dir.join(&filename)).await;
        if !found.is_empty() {
            info!(
                "Read loaders {:?} from the jar of profile mod '{}'",
                found, mod_name
            );
            loader_skip = (!found.iter().any(|loader| accepted_loaders.contains(loader)))
                .then_some(ModResolutionStatus::LoaderMismatch);
            outcome.jar_loaders = found;
        }
    }

    if let Some(status) = loader_skip {
        debug!(
            "Skipping profile mod '{}' because it does not support loader {:?}",
            mod_name, accepted_loaders
        );
        return ModOutcome {
            status,
            jar_loaders: outcome.jar_loaders,
            ..Default::default()
        };
    }

    outcome.status = try_add_mod_to_final_list(
        canonical_key,
        filename,
        mod_cache_dir,
        final_mods,
        mod_type_str,
        mod_name,
        project_id,
        enable_blocked_mods_check,
        get_sha1_from_source(&mod_info.source),
    )
    .await;

    outcome
}

fn same_version_format(version: &str, other: &str) -> bool {
    fn words(version: &str) -> impl Iterator<Item = &str> {
        version.split(|c: char| c.is_ascii_digit()).filter(|word| !word.is_empty())
    }
    words(version).eq(words(other))
}

pub fn is_newer(version: &str, other: &str) -> bool {
    is_newer_version(version, other).unwrap_or_else(|| {
        same_version_format(version, other) && compare_versions(version, other).is_gt()
    })
}

fn is_newer_mod(entry: &Mod, other: &Mod) -> bool {
    match (&entry.version, &other.version) {
        (Some(version), Some(other)) => is_newer(version, other),
        _ => false,
    }
}

pub async fn resolve_mod_list(
    mods: &[Mod],
    accepted_loaders: &[ModLoader],
    minecraft_version: &str,
    mod_cache_dir: &PathBuf,
    final_mods: &mut HashMap<String, TargetMod>,
    enable_blocked_mods_check: bool,
) -> HashMap<Uuid, ModOutcome> {
    let mut outcomes = HashMap::new();
    let mut chosen: HashMap<String, &Mod> = HashMap::new();
    let mut superseded = HashMap::new();
    for entry in mods {
        let newer = get_canonical_key_profile(&entry.source)
            .and_then(|key| chosen.get(&key))
            .filter(|current| is_newer_mod(current, entry));
        let outcome = resolve_profile_mod(
            entry,
            accepted_loaders,
            minecraft_version,
            mod_cache_dir,
            if newer.is_some() { &mut superseded } else { &mut *final_mods },
            enable_blocked_mods_check,
        )
        .await;

        if outcome.status == ModResolutionStatus::Included {
            if let Some(newer) = newer {
                info!(
                    "Leaving out {:?} of mod {:?}: the same list also has {:?}",
                    entry.version, entry.display_name, newer.version
                );
            } else if let Some(key) = &outcome.canonical_key {
                chosen.insert(key.clone(), entry);
            }
        }
        outcomes.insert(entry.id, outcome);
    }
    outcomes
}

async fn jar_entry_names(jar: &Path) -> Vec<String> {
    let Ok(file) = fs::File::open(jar).await else {
        return Vec::new();
    };
    let Ok(zip) = ZipFileReader::with_tokio(tokio::io::BufReader::new(file)).await else {
        return Vec::new();
    };
    zip.file()
        .entries()
        .iter()
        .filter_map(|entry| entry.filename().as_str().ok().map(str::to_string))
        .collect()
}

async fn is_zip_without_mod(file: &Path) -> bool {
    let is_zip = file.extension().is_some_and(|extension| extension.eq_ignore_ascii_case("zip"));
    if !is_zip || jar_entry_names(file).await.iter().any(|name| name.ends_with(".class")) {
        return false;
    }
    match dropped_content::detect(file).await {
        DroppedKind::ResourcePack
        | DroppedKind::ShaderPack
        | DroppedKind::DataPack
        | DroppedKind::ResourceAndDataPack => true,
        _ => is_world_archive(file.to_path_buf()).await,
    }
}

async fn is_world_archive(file: PathBuf) -> bool {
    tokio::task::spawn_blocking(move || contains_world(&file))
        .await
        .is_ok_and(|found| found.unwrap_or(false))
}

pub async fn jar_loaders(jar: &Path) -> Vec<ModLoader> {
    let names = jar_entry_names(jar).await;
    ModLoader::MODDED
        .into_iter()
        .filter(|loader| {
            loader
                .jar_manifest()
                .is_some_and(|manifest| names.iter().any(|name| name == manifest))
        })
        .collect()
}

const CONNECTOR_PACKAGE: &str = "org/sinytra/connector/";

pub async fn is_sinytra_connector(jar: &Path) -> bool {
    let named_like_connector = jar
        .file_name()
        .is_some_and(|name| name.to_string_lossy().to_ascii_lowercase().contains("connector"));
    named_like_connector
        && jar_entry_names(jar)
            .await
            .iter()
            .any(|name| name.starts_with(CONNECTOR_PACKAGE))
}

async fn accepted_loaders(
    profile_loader: ModLoader,
    minecraft_version: &str,
    mods: impl Iterator<Item = &Mod>,
    custom_mods: &[CustomModInfo],
    loose_jars: &[PathBuf],
    mod_cache_dir: &Path,
) -> Vec<ModLoader> {
    if !matches!(profile_loader, ModLoader::Forge | ModLoader::NeoForge) {
        return vec![profile_loader];
    }
    let managed = mods
        .filter(|entry| entry.enabled && entry.targets_game_version(minecraft_version))
        .filter(|entry| entry.supports_loader(profile_loader) != Some(false))
        .filter_map(|entry| profile_state::get_profile_mod_filename(&entry.source).ok())
        .map(|filename| mod_cache_dir.join(filename));
    let custom = custom_mods
        .iter()
        .filter(|info| info.is_enabled)
        .map(|info| info.path.clone());
    for jar in managed.chain(custom).chain(loose_jars.iter().cloned()) {
        if is_sinytra_connector(&jar).await {
            info!("Sinytra Connector found, Fabric mods are loaded too: {}", jar.display());
            return vec![profile_loader, ModLoader::Fabric];
        }
    }
    vec![profile_loader]
}

fn leave_out(
    replaced: &HashMap<String, String>,
    final_mods: &mut HashMap<String, TargetMod>,
    report: &mut ModResolutionReport,
) {
    for (key, winner) in replaced {
        info!("Leaving out mod '{}': '{}' is the same mod", key, winner);
        final_mods.remove(key);
    }
    report.mark_shadowed(replaced);
}

async fn drop_duplicate_mods(
    profile: &Profile,
    sync_pack_mods: &[Mod],
    final_mods: &mut HashMap<String, TargetMod>,
    report: &mut ModResolutionReport,
) -> Result<()> {
    if !matches!(profile.loader, ModLoader::Forge | ModLoader::NeoForge) {
        return Ok(());
    }
    let shared_keys = report.included_keys(sync_pack_mods);
    let mut own_keys = report.included_keys(&profile.mods);
    own_keys.extend(final_mods.keys().filter(|key| key.starts_with("local:")).cloned());
    let player_keys: HashSet<String> = shared_keys.union(&own_keys).cloned().collect();

    let mods = final_mods.clone();
    let shadowed =
        tokio::task::spawn_blocking(move || find_shadowed(&mods, &shared_keys, &own_keys)).await?;
    leave_out(&shadowed, final_mods, report);

    let mods = final_mods.clone();
    let older = tokio::task::spawn_blocking(move || find_older_copies(&mods, &player_keys)).await?;
    leave_out(&older, final_mods, report);
    Ok(())
}

// --- Helper function to resolve the final list of mods (Focus on Modrinth) ---
// Renamed loader parameter to loader_str for clarity
pub async fn resolve_target_mods(
    profile: &Profile,
    norisk_config: Option<&NoriskModpacksConfig>,
    custom_mod_infos: Option<&[CustomModInfo]>,
    extra_mods: &[Mod],
    loose_jars: &[PathBuf],
    minecraft_version: &str,
    loader_str: &str,
    mod_cache_dir: &PathBuf,
) -> Result<(Vec<TargetMod>, ModResolutionReport)> {
    let mut final_mods: HashMap<String, TargetMod> = HashMap::new(); // Key: Canonical Mod Identifier
    let mut report = ModResolutionReport::new(minecraft_version, loader_str);

    let enable_blocked_mods_check = profile.selected_norisk_pack_id.is_some();

    if enable_blocked_mods_check {
        debug!("Blocked mods check is enabled (NoRisk pack selected)");
    } else {
        debug!("Blocked mods check is disabled (no NoRisk pack selected)");
    }

    // 1. Process Pack Mods (Only Modrinth)
    let effective_pack_id = profile.effective_norisk_pack_id().await;
    if let (Some(pack_id), Some(config)) = (effective_pack_id.as_ref(), norisk_config) {
        info!("Resolving mods from selected Norisk Pack: '{}'", pack_id);
        match config.get_resolved_pack_definition(pack_id) {
            Ok(pack_definition) => {
                for mod_entry in &pack_definition.mods {
                    let outcome = resolve_pack_entry(
                        mod_entry,
                        pack_id,
                        profile,
                        minecraft_version,
                        loader_str,
                        mod_cache_dir,
                        &mut final_mods,
                        enable_blocked_mods_check,
                    )
                    .await;
                    report.pack.insert(mod_entry.id.clone(), outcome);
                }
            }
            Err(e) => {
                warn!(
                    "Could not resolve Norisk Pack definition for pack ID '{}': {}. Skipping pack mods.",
                    pack_id, e
                );
                report.pack_resolve_failed = true;
            }
        }
    }

    // 2. Process Profile Mods (Only Modrinth for Overrides)
    info!(
        "Resolving manually added/overridden mods for profile: '{}'",
        profile.name
    );
    let accepted_loaders = accepted_loaders(
        profile.loader,
        minecraft_version,
        extra_mods.iter().chain(profile.mods.iter()),
        custom_mod_infos.unwrap_or_default(),
        loose_jars,
        mod_cache_dir,
    )
    .await;
    for mods in [extra_mods, profile.mods.as_slice()] {
        let outcomes = resolve_mod_list(
            mods,
            &accepted_loaders,
            minecraft_version,
            mod_cache_dir,
            &mut final_mods,
            enable_blocked_mods_check,
        )
        .await;
        report.profile.extend(outcomes);
    }

    // 3. Process Custom Mods (Add if enabled)
    info!(
        "Resolving custom (local) mods for profile: '{}'",
        profile.name
    );
    if let Some(custom_mods) = custom_mod_infos {
        let mut custom_mods_added = 0;
        for info in custom_mods {
            if info.is_enabled {
                if is_filename_blocked_by_config(&info.filename, enable_blocked_mods_check).await {
                    info!(
                        "Skipping custom mod '{}' because filename is blocked by configuration",
                        info.filename
                    );
                    continue;
                }
                
                // Create a unique key for the HashMap
                let canonical_key = format!("local:{}", info.filename);

                // Custom mods use direct path, not cache path - no exists() check needed
                let target = TargetMod {
                    filename: info.filename.clone(),
                    cache_path: info.path.clone(),
                    sha1: None, // Local custom mods don't have known SHA1
                };

                // Use the unique canonical key
                if final_mods.insert(canonical_key.clone(), target).is_none() {
                    debug!(
                        "Adding enabled custom mod to target list: {}",
                        info.filename
                    );
                    custom_mods_added += 1;
                } else {
                    // This should not happen if canonical keys are unique, but log just in case
                    warn!("Custom mod canonical key collision: {}", canonical_key);
                }
            } else {
                debug!("Skipping disabled custom mod: {}", info.filename);
            }
        }
        info!(
            "Added {} enabled custom mods to the target list.",
            custom_mods_added
        );
    } else {
        info!("No custom mod information provided for resolving.");
    }

    report.resolve_overrides(&final_mods);
    mark_replaced_pack_mods(&mut report.pack, &final_mods, loose_jars).await?;
    drop_duplicate_mods(profile, extra_mods, &mut final_mods, &mut report).await?;

    let final_target_list: Vec<TargetMod> = final_mods.into_values().collect();
    info!(
        "Resolved {} total target mods for sync (incl. custom & overrides).",
        final_target_list.len()
    );
    debug!("Final target mods for sync: {:?}", final_target_list);
    Ok((final_target_list, report))
}

/// Collects loose jars sitting directly in `<instance>/mods`.
///
/// Fabric normally treats that directory as *the* mods folder, but we point
/// `fabric.modsFolder` at the launcher-managed per-profile subdirectory, and
/// `FabricLoaderImpl.getModsDirectory0()` picks one or the other — it does not merge:
///
/// ```text
/// return directory != null ? Paths.get(directory) : gameDir.resolve("mods");
/// ```
///
/// So anything dropped into `mods/` — a jar the user dragged in, or the `overrides/mods`
/// of an installed .mrpack — silently never loads. Forge/NeoForge do not have that problem:
/// FML scans `<instance>/mods` itself, and our own loader merges `nrc.modsFolder` with
/// `nrc.addMods`. Feeding these jars through addMods gives Fabric the same behaviour.
///
/// Only the top level is scanned, so the managed `nrc-<mc>-<loader>[-<uuid>]` subdirectory
/// (and any other subfolder) is left alone.
pub async fn collect_instance_root_mods(instance_path: &std::path::Path) -> Vec<PathBuf> {
    let mods_dir = instance_path.join("mods");
    let mut out = Vec::new();

    let mut entries = match fs::read_dir(&mods_dir).await {
        Ok(e) => e,
        Err(_) => return out, // No mods dir yet — nothing to add.
    };
    while let Ok(Some(entry)) = entries.next_entry().await {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        // Anything not ending in .jar is skipped, which also covers the `.disabled`
        // convention launchers use to park a mod without deleting it.
        if path
            .extension()
            .and_then(|e| e.to_str())
            .map_or(true, |e| !e.eq_ignore_ascii_case("jar"))
        {
            continue;
        }
        out.push(path);
    }
    out.sort();
    out
}

/// Creates a Fabric addMods meta file that lists one absolute path per line for the provided
/// target mods, followed by any loose jars from `<instance>/mods` (see
/// [`collect_instance_root_mods`]). Returns the absolute path to the created meta file.
pub async fn create_fabric_add_mods_meta(
    profile_id: Uuid,
    minecraft_version: &str,
    target_mods: &[TargetMod],
    extra_jars: &[PathBuf],
) -> crate::error::Result<PathBuf> {
    let runtime_dir = LAUNCHER_DIRECTORY.meta_dir().join("runtime");
    fs::create_dir_all(&runtime_dir).await?;

    let meta_file_path = runtime_dir.join(format!(
        "nrc_fabric_mods_{}_{}.txt",
        profile_id, minecraft_version
    ));

    let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut meta_contents = String::new();
    for p in target_mods
        .iter()
        .map(|tm| tm.cache_path.to_string_lossy().replace("\\", "/"))
        .chain(
            extra_jars
                .iter()
                .map(|p| p.to_string_lossy().replace("\\", "/")),
        )
    {
        // A managed mod could also sit in mods/ — list it only once.
        if !seen.insert(p.clone()) {
            continue;
        }
        meta_contents.push_str(&p);
        meta_contents.push('\n');
    }
    fs::write(&meta_file_path, meta_contents).await?;
    Ok(meta_file_path)
}

/// Creates the meta file and returns the formatted JVM argument string for Fabric addMods
pub async fn build_fabric_add_mods_arg(
    profile_id: Uuid,
    minecraft_version: &str,
    target_mods: &[TargetMod],
    extra_jars: &[PathBuf],
) -> crate::error::Result<String> {
    let meta =
        create_fabric_add_mods_meta(profile_id, minecraft_version, target_mods, extra_jars).await?;
    Ok(format!(
        "-Dfabric.addMods=@{}",
        meta.to_string_lossy().replace("\\", "/")
    ))
}

/// Creates a Forge addMods meta file listing ALL mod JARs (absolute paths, one per line).
/// ForgeModLoader reads this via `-Dnrc.addMods=@<meta>` and registers each JAR with ModListHelper.
pub async fn build_forge_add_mods_meta(
    profile_id: Uuid,
    minecraft_version: &str,
    target_mods: &[TargetMod],
) -> crate::error::Result<PathBuf> {
    let runtime_dir = LAUNCHER_DIRECTORY.meta_dir().join("runtime");
    fs::create_dir_all(&runtime_dir).await?;

    let meta_file_path = runtime_dir.join(format!(
        "nrc_forge_mods_{}_{}.txt",
        profile_id, minecraft_version
    ));

    let mod_paths = link_cached_mods(
        target_mods,
        &LAUNCHER_DIRECTORY.meta_dir().join("mod_cache"),
        &profile_links_dir(profile_id, minecraft_version),
    )
    .await?;

    let mut meta_contents = String::new();
    for path in mod_paths {
        let p = path.to_string_lossy().replace("\\", "/");
        meta_contents.push_str(&p);
        meta_contents.push('\n');
    }

    fs::write(&meta_file_path, meta_contents).await?;
    Ok(meta_file_path)
}
