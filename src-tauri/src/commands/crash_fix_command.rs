use crate::commands::content_command::InstallContentPayload;
use crate::commands::file_command::set_file_enabled;
use crate::error::{AppError, CommandError};
use crate::config::{ProjectDirsExt, LAUNCHER_DIRECTORY};
use crate::integrations::modrinth::{self, ModrinthVersion};
use crate::integrations::unified_mod::{self, ModPlatform, UnifiedModVersionsParams, UnifiedVersion};
use crate::minecraft::downloads::mod_resolver::resolve_target_mods;
use crate::state::profile_state::{get_profile_mod_filename, installed_dependency, mod_platform_ids, mod_project_key, Mod, ModLoader, ModSource, NoriskModIdentifier, Profile};
use crate::state::state_manager::State;
use crate::sync::model::VersionOverride;
use crate::sync::paths::pack_mods_dir;
use crate::sync::profile_mods::{self, ProfileSyncModStatus, ProfileSyncPackMod};
use crate::utils::local_mods::{self, LocalMod};
use crate::utils::mod_config::{read_mod_links, ModLinks};
use log::{info, warn};
use serde::{Deserialize, Serialize};
use std::cmp::Reverse;
use std::collections::HashSet;
use std::path::PathBuf;
use uuid::Uuid;

// Apply / revert a crash-analysis fix on a profile. Returns an opaque AppliedFix token for undo.
// update_mod + resolve_conflict cover Modrinth and CurseForge (platform from the installed mod);
// install_mod is Modrinth-only. Unsupported cases return Skipped instead of touching the wrong mod.

/// Mirror of the launcher TS `CrashAction` (extra fields are ignored).
#[derive(Deserialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct CrashActionDto {
    #[serde(rename = "type")]
    pub action_type: String,
    pub target: String,
    pub target_version: Option<String>,
    pub targets: Option<Vec<String>>,      // resolve_conflict: the incompatible mod set
    pub direction: Option<String>,         // resolve_conflict: "upgrade" | "downgrade"
}

#[derive(Serialize, Deserialize, Clone)]
pub struct ConflictRevert {
    pub mod_id: Uuid,
    pub prev: UnifiedVersion,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct SyncPinRevert {
    pub pack_id: Uuid,
    pub mod_id: Uuid,
    pub mc_version: String,
    pub prev: Option<VersionOverride>,
}

impl SyncPinRevert {
    async fn set(&self, state: &State, value: Option<VersionOverride>) -> Result<(), CommandError> {
        state
            .sync_pack_manager
            .set_mod_version_override(self.pack_id, self.mod_id, &self.mc_version, value)
            .await?;
        Ok(())
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
pub struct ModCopies {
    pub mod_ids: Vec<Uuid>,
    pub sync_mods: Vec<(Uuid, String)>,
    pub files: Vec<String>,
}

impl ModCopies {
    fn is_empty(&self) -> bool {
        self.mod_ids.is_empty() && self.sync_mods.is_empty() && self.files.is_empty()
    }

    fn contains(&self, other: &ModCopies) -> bool {
        other.mod_ids.iter().all(|id| self.mod_ids.contains(id))
            && other.sync_mods.iter().all(|entry| self.sync_mods.contains(entry))
            && other.files.iter().all(|file| self.files.contains(file))
    }

    fn add(&mut self, other: &ModCopies) {
        self.mod_ids.extend(&other.mod_ids);
        self.sync_mods.extend(other.sync_mods.iter().cloned());
        self.files.extend(other.files.iter().cloned());
    }

    async fn switch_off(&self, state: &State, profile_id: Uuid) -> Result<(), CommandError> {
        for (done, file) in self.files.iter().enumerate() {
            if let Err(e) = set_file_enabled(file.clone(), false).await {
                switch_on_files(&self.files[..done]).await?;
                return Err(e);
            }
        }
        self.set_managed(state, profile_id, false).await
    }

    async fn switch_on(&self, state: &State, profile_id: Uuid) -> Result<(), CommandError> {
        self.set_managed(state, profile_id, true).await?;
        switch_on_files(&self.files).await
    }

    async fn set_managed(&self, state: &State, profile_id: Uuid, enabled: bool) -> Result<(), CommandError> {
        state.sync_pack_manager.set_profile_exclusions(profile_id, &self.sync_mods, !enabled).await?;
        state.profile_manager.set_mods_enabled(profile_id, &self.mod_ids, enabled).await?;
        Ok(())
    }
}

async fn switch_on_files(files: &[String]) -> Result<(), CommandError> {
    for file in files {
        set_file_enabled(file.clone(), true).await?;
    }
    Ok(())
}

/// Revert token — opaque to the UI; passed straight back to `revert_crash_fix`.
#[derive(Serialize, Deserialize, Clone)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum AppliedFix {
    Disable { profile_id: Uuid, copies: ModCopies },
    Enable { profile_id: Uuid, mod_id: Uuid },
    NoriskMod {
        profile_id: Uuid,
        changed: Vec<(NoriskModIdentifier, bool)>,
    },
    Install { profile_id: Uuid, new_mod_id: Uuid },
    Loader {
        profile_id: Uuid,
        loader_key: String,
        prev_use_overwrite: bool,
        prev_legacy: Option<String>,
        prev_map: Option<String>,
    },
    Modver { profile_id: Uuid, mod_id: Uuid, prev: UnifiedVersion },
    Replace { profile_id: Uuid, prev: Mod },
    Conflict {
        profile_id: Uuid,
        mods: Vec<ConflictRevert>,
        #[serde(default)]
        sync_pins: Vec<SyncPinRevert>,
    },
    EnableSync { profile_id: Uuid, pack_id: Uuid, mod_key: String },
    Pack { profile_id: Uuid, prev_pack_id: Option<String> },
    Repair { profile_id: Uuid },
}

#[derive(Serialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum ApplyOutcome {
    Applied { fix: AppliedFix },
    Skipped { mods: Vec<SkippedTarget> },
}

#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SkipReason {
    NotFound,
    NoVersion,
    ManualUpdate,
    UpToDate,
    AlreadyEnabled,
    AlreadyDisabled,
    Unsupported,
}

#[derive(Serialize, Debug, PartialEq, Eq)]
pub struct SkippedTarget {
    pub target: String,
    pub reason: SkipReason,
}

fn norm(s: &str) -> String {
    s.chars().filter(|c| c.is_ascii_alphanumeric()).map(|c| c.to_ascii_lowercase()).collect()
}

fn source_file_name(m: &Mod) -> Option<&str> {
    match &m.source {
        ModSource::Local { file_name } => Some(file_name),
        ModSource::Url { file_name, .. } => file_name.as_deref(),
        ModSource::Modrinth { file_name, .. } => Some(file_name),
        ModSource::CurseForge { file_name, .. } => Some(file_name),
        _ => None,
    }
}

fn is_mod_title(text: &str, wanted: &str) -> bool {
    let words: Vec<String> = text_words(&text.to_lowercase()).map(norm).filter(|word| !word.is_empty()).collect();
    let mut title = String::new();
    words.iter().enumerate().any(|(i, word)| {
        title.push_str(word);
        title == wanted && words.get(i + 1).map_or(true, |next| ends_title(next))
    })
}

fn matches_target(target: &str, name: Option<&str>, file: Option<&str>, project_id: Option<&str>) -> bool {
    let wanted = norm(target);
    [name, file].into_iter().flatten().any(|text| is_mod_title(text, &wanted)) || project_id.is_some_and(|p| norm(p) == wanted)
}

/// find the installed mod for a mod-id, preferring the enabled instance (a disabled one isn't the
/// active culprit). None when unsure.
fn find_installed_mod<'a>(profile: &'a Profile, target: &str) -> Option<&'a Mod> {
    let matches = |m: &&Mod| {
        let project_id = match &m.source {
            ModSource::Modrinth { project_id, .. } => Some(project_id.as_str()),
            _ => None,
        };
        matches_target(target, m.display_name.as_deref(), source_file_name(m), project_id)
    };
    profile.mods.iter().find(|m| m.enabled && matches(m)).or_else(|| profile.mods.iter().find(matches))
}

fn find_sync_mod<'a>(sync_mods: &'a [ProfileSyncPackMod], target: &str) -> Option<&'a ProfileSyncPackMod> {
    sync_mods
        .iter()
        .filter(|entry| {
            matches_target(target, Some(&entry.display_name), entry.filename.as_deref(), entry.project_id.as_deref())
        })
        .max_by_key(|entry| entry.is_switched_on())
}

const LOADER_NAMES: [&str; 4] = ["fabric", "forge", "neoforge", "quilt"];

fn is_version_word(word: &str) -> bool {
    let number = word.strip_prefix("mc").or_else(|| word.strip_prefix('v')).unwrap_or(word);
    number.starts_with(|c: char| c.is_ascii_digit())
}

fn ends_title(word: &str) -> bool {
    is_version_word(word) || LOADER_NAMES.contains(&word) || word == "universal"
}

fn text_words(lowercase: &str) -> impl Iterator<Item = &str> {
    lowercase.trim_end_matches(".jar").split(['-', '_', '+', ' '])
}

fn title_from_file(file: &str) -> String {
    text_words(&file.to_lowercase())
        .take_while(|word| !is_version_word(word))
        .filter(|word| !LOADER_NAMES.contains(word))
        .collect()
}

struct ModIdentity<'a> {
    name: String,
    file_title: String,
    project: Option<(&'a str, &'a str)>,
}

impl<'a> ModIdentity<'a> {
    fn new(name: Option<&str>, file: Option<&str>, project: Option<(&'a str, &'a str)>) -> Self {
        Self { name: name.map(norm).unwrap_or_default(), file_title: file.map(title_from_file).unwrap_or_default(), project }
    }

    fn of_profile_mod(m: &'a Mod) -> Self {
        Self::new(m.display_name.as_deref(), source_file_name(m), mod_project_key(&m.source))
    }

    fn of_sync_mod(entry: &'a ProfileSyncPackMod) -> Self {
        let project = entry.platform.as_deref().zip(entry.project_id.as_deref());
        Self::new(Some(&entry.display_name), entry.filename.as_deref(), project)
    }

    fn is_same_mod(&self, other: &ModIdentity) -> bool {
        (self.project.is_some() && self.project == other.project)
            || (!self.name.is_empty() && self.name == other.name)
            || (!self.file_title.is_empty() && self.file_title == other.file_title)
    }
}

pub fn enabled_copies(profile: &Profile, sync_mods: &[ProfileSyncPackMod], local_mods: Vec<LocalMod>, target: &str) -> Option<ModCopies> {
    let files: Vec<String> = local_mods_of(local_mods, target).into_iter().map(|m| m.path).collect();
    let culprit = match (find_installed_mod(profile, target), find_sync_mod(sync_mods, target)) {
        (None, None) if files.is_empty() => return None,
        (Some(m), _) if m.enabled => ModIdentity::of_profile_mod(m),
        (_, Some(entry)) if entry.is_switched_on() => ModIdentity::of_sync_mod(entry),
        _ => return Some(ModCopies { files, ..Default::default() }),
    };
    Some(ModCopies {
        mod_ids: profile
            .mods
            .iter()
            .filter(|m| m.enabled && ModIdentity::of_profile_mod(m).is_same_mod(&culprit))
            .map(|m| m.id)
            .collect(),
        sync_mods: sync_mods
            .iter()
            .filter(|entry| entry.is_switched_on() && ModIdentity::of_sync_mod(entry).is_same_mod(&culprit))
            .map(|entry| (entry.pack_id, entry.mod_key.clone()))
            .collect(),
        files,
    })
}

#[derive(Clone, Debug)]
pub struct SwitchedOnMod {
    pub name: String,
    pub copy: ModCopies,
    pub links: ModLinks,
}

pub fn add_dependents(copies: &mut ModCopies, mods: &[SwitchedOnMod], pack: &[ModLinks]) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    loop {
        let (off, on): (Vec<_>, Vec<_>) = mods.iter().partition(|m| copies.contains(&m.copy));
        let available: HashSet<&String> = on.iter().map(|m| &m.links).chain(pack).flat_map(|links| &links.provides).collect();
        let lost: HashSet<&String> = off.iter().flat_map(|m| &m.links.provides).filter(|id| !available.contains(id)).collect();
        let dependents: Vec<_> = on.into_iter().filter(|m| m.links.requires.iter().any(|id| lost.contains(id))).collect();
        if dependents.is_empty() {
            return names;
        }
        for dependent in dependents {
            copies.add(&dependent.copy);
            if !names.contains(&dependent.name) {
                names.push(dependent.name.clone());
            }
        }
    }
}

struct ModJar {
    name: String,
    copy: ModCopies,
    jar: PathBuf,
}

fn switched_on_jars(profile: &Profile, sync_mods: &[ProfileSyncPackMod], local_mods: &[LocalMod]) -> Vec<ModJar> {
    let cache_dir = mod_cache_dir();
    let own = profile.mods.iter().filter(|m| m.enabled && m.targets_game_version(&profile.game_version)).filter_map(|m| {
        let file = get_profile_mod_filename(&m.source).ok()?;
        Some(ModJar {
            name: m.display_name.clone().unwrap_or_else(|| file.clone()),
            copy: ModCopies { mod_ids: vec![m.id], ..Default::default() },
            jar: cache_dir.join(file),
        })
    });
    let synced = sync_mods.iter().filter(|entry| entry.is_switched_on()).filter_map(|entry| {
        let dir = if entry.mod_id.is_some() { cache_dir.clone() } else { pack_mods_dir(entry.pack_id) };
        Some(ModJar {
            name: entry.display_name.clone(),
            copy: ModCopies { sync_mods: vec![(entry.pack_id, entry.mod_key.clone())], ..Default::default() },
            jar: dir.join(entry.filename.as_ref()?),
        })
    });
    let files = local_mods.iter().map(|m| ModJar {
        name: m.file_name.clone(),
        copy: ModCopies { files: vec![m.path.clone()], ..Default::default() },
        jar: PathBuf::from(&m.path),
    });
    own.chain(synced).chain(files).collect()
}

fn mod_cache_dir() -> PathBuf {
    LAUNCHER_DIRECTORY.meta_dir().join("mod_cache")
}

async fn pack_jars(state: &State, profile: &Profile) -> Result<Vec<PathBuf>, CommandError> {
    let pack_only = Profile { mods: Vec::new(), ..profile.clone() };
    let config = state.norisk_pack_manager.get_config().await;
    let loader = profile.loader.as_str();
    let (targets, _) =
        resolve_target_mods(&pack_only, Some(&config), None, &[], &[], &profile.game_version, loader, &mod_cache_dir()).await?;
    Ok(targets.into_iter().map(|target| target.cache_path).collect())
}

fn links_of(jar: &PathBuf, loader: ModLoader) -> ModLinks {
    read_mod_links(jar, loader).unwrap_or_else(|e| {
        warn!("[CrashFix] Could not read what {} needs: {}", jar.display(), e);
        ModLinks::default()
    })
}

struct DisablePlan {
    copies: ModCopies,
    dependents: Vec<String>,
}

async fn plan_disable(state: &State, profile: &Profile, target: &str) -> Result<Option<DisablePlan>, CommandError> {
    let sync_mods = profile_mods::load_for_profile(state, profile).await?;
    let local_mods = local_mods::switched_on(profile.id).await?;
    let jars = switched_on_jars(profile, &sync_mods, &local_mods);
    let Some(mut copies) = enabled_copies(profile, &sync_mods, local_mods, target) else {
        return Ok(None);
    };
    if copies.is_empty() {
        return Ok(Some(DisablePlan { copies, dependents: Vec::new() }));
    }
    let pack_jars = pack_jars(state, profile).await?;
    let loader = profile.loader;
    let plan = tokio::task::spawn_blocking(move || {
        let mods: Vec<SwitchedOnMod> =
            jars.into_iter().map(|m| SwitchedOnMod { links: links_of(&m.jar, loader), name: m.name, copy: m.copy }).collect();
        let pack: Vec<ModLinks> = pack_jars.iter().map(|jar| links_of(jar, loader)).collect();
        let dependents = add_dependents(&mut copies, &mods, &pack);
        DisablePlan { copies, dependents }
    })
    .await
    .map_err(|e| AppError::Other(format!("Could not read what the mods need: {e}")))?;
    Ok(Some(plan))
}

#[tauri::command]
pub async fn get_crash_fix_dependents(profile_id: Uuid, target: String) -> Result<Vec<String>, CommandError> {
    let state = State::get().await?;
    let profile = state.profile_manager.get_profile(profile_id).await?;
    Ok(plan_disable(&state, &profile, &target).await?.map(|plan| plan.dependents).unwrap_or_default())
}

enum Installed<'a> {
    Profile(&'a Mod),
    Sync(ProfileSyncPackMod),
}

async fn find_target<'a>(state: &State, profile: &'a Profile, target: &str) -> Result<Option<Installed<'a>>, CommandError> {
    let profile_mod = find_installed_mod(profile, target);
    if let Some(m) = profile_mod.filter(|m| m.enabled) {
        return Ok(Some(Installed::Profile(m)));
    }
    let sync_mod = find_sync_mod(&profile_mods::load_for_profile(state, profile).await?, target).cloned();
    Ok(match (profile_mod, sync_mod) {
        (_, Some(entry)) if entry.is_switched_on() => Some(Installed::Sync(entry)),
        (Some(m), _) => Some(Installed::Profile(m)),
        (None, entry) => entry.map(Installed::Sync),
    })
}

pub fn local_mods_of(mods: Vec<LocalMod>, target: &str) -> Vec<LocalMod> {
    let wanted = norm(target);
    let (declared, others): (Vec<_>, Vec<_>) = mods.into_iter().partition(|m| m.ids.iter().any(|id| norm(id) == wanted));
    if !declared.is_empty() || wanted.is_empty() {
        return declared;
    }
    others.into_iter().filter(|m| m.ids.is_empty() && matches_target(target, None, Some(&m.file_name), None)).collect()
}

async fn sync_mod_versions(entry: &ProfileSyncPackMod, loader: &str) -> Result<Option<(Uuid, Vec<UnifiedVersion>)>, CommandError> {
    let platform = match entry.platform.as_deref() {
        Some("modrinth") => ModPlatform::Modrinth,
        Some("curseforge") => ModPlatform::CurseForge,
        _ => return Ok(None),
    };
    let (Some(mod_id), Some(project_id)) = (entry.mod_id, entry.project_id.as_deref()) else {
        return Ok(None);
    };
    Ok(Some((mod_id, unified_versions(platform, project_id, loader).await?)))
}

async fn switch_on_sync(state: &State, profile_id: Uuid, entry: &ProfileSyncPackMod) -> Result<AppliedFix, CommandError> {
    state
        .sync_pack_manager
        .set_profile_exclusions(profile_id, &[(entry.pack_id, entry.mod_key.clone())], false)
        .await?;
    Ok(AppliedFix::EnableSync { profile_id, pack_id: entry.pack_id, mod_key: entry.mod_key.clone() })
}

async fn pin_sync_version(state: &State, profile: &Profile, entry: &ProfileSyncPackMod, mod_id: Uuid, version_id: &str) -> Result<SyncPinRevert, CommandError> {
    let pin = SyncPinRevert {
        pack_id: entry.pack_id,
        mod_id,
        mc_version: profile.game_version.clone(),
        prev: entry
            .version_id
            .clone()
            .filter(|_| entry.pinned)
            .map(|version_id| VersionOverride::Pin { version_id }),
    };
    pin.set(state, Some(VersionOverride::Pin { version_id: version_id.to_string() })).await?;
    Ok(pin)
}

fn find_version<'a, T>(versions: &[&'a T], want: &str, number: impl Fn(&'a T) -> &'a str) -> Option<&'a T> {
    let is_build_of = |v: &&&'a T| {
        number(v).strip_prefix(want).is_some_and(|rest| !rest.starts_with(|c: char| c.is_ascii_digit()))
    };
    versions.iter().find(|v| number(v) == want).or_else(|| versions.iter().find(is_build_of)).copied()
}

fn version_words(text: &str, mc: &str) -> HashSet<String> {
    let after = |word: &str, prefix: &str| {
        word.strip_prefix(prefix).filter(|rest| rest.starts_with(|c: char| c.is_ascii_digit())).map(str::to_string)
    };
    text.to_lowercase()
        .trim_end_matches(".jar")
        .split(|c: char| !c.is_alphanumeric() && c != '.')
        .map(|word| word.trim_matches('.'))
        .filter(|word| !word.is_empty() && *word != mc && after(word, "mc").is_none() && !LOADER_NAMES.contains(word))
        .map(|word| after(word, "v").unwrap_or_else(|| word.to_string()))
        .collect()
}

fn find_curseforge_version<'a>(versions: &[&'a UnifiedVersion], want: &str, mc: &str) -> Option<&'a UnifiedVersion> {
    let wanted = version_words(want, mc);
    if wanted.is_empty() {
        return None;
    }
    let fewest_words = |v: &UnifiedVersion| {
        let names = v.files.iter().map(|f| &f.filename).chain([&v.name]);
        names.map(|name| version_words(name, mc)).filter(|words| wanted.is_subset(words)).map(|words| words.len()).min()
    };
    versions
        .iter()
        .filter(|v| v.source == ModPlatform::CurseForge)
        .filter_map(|v| Some((*v, fewest_words(v)?)))
        .min_by_key(|(v, words)| (*words, Reverse(v.date_published.as_str())))
        .map(|(v, _)| v)
}

pub fn pick_update_target<'a>(versions: &'a [UnifiedVersion], want: Option<&str>, mc: &str) -> Option<&'a UnifiedVersion> {
    let playable: Vec<&UnifiedVersion> = versions.iter().filter(|v| v.game_versions.iter().any(|g| g == mc)).collect();
    want.and_then(|w| find_curseforge_version(&playable, w, mc).or_else(|| find_version(&playable, w, |v| &v.version_number)))
        .or_else(|| playable.iter().copied().max_by(|a, b| a.date_published.cmp(&b.date_published)))
}

/// resolve a Modrinth version for slug+mc+loader, preferring an exact version_number, else newest.
async fn resolve_version(
    slug: &str,
    mc: &str,
    loader: &str,
    want: Option<&str>,
) -> Result<Option<ModrinthVersion>, CommandError> {
    let versions =
        modrinth::get_mod_versions(slug.to_string(), Some(vec![loader.to_string()]), Some(vec![mc.to_string()])).await?;
    if versions.is_empty() {
        return Ok(None);
    }
    if let Some(v) = want.and_then(|w| find_version(&versions.iter().collect::<Vec<_>>(), w, |v| &v.version_number)) {
        return Ok(Some(v.clone()));
    }
    Ok(versions.into_iter().next())
}

fn skipped(target: &str, reason: SkipReason) -> SkippedTarget {
    SkippedTarget { target: target.to_string(), reason }
}

fn skip(target: &str, reason: SkipReason) -> ApplyOutcome {
    ApplyOutcome::Skipped { mods: vec![skipped(target, reason)] }
}

/// pick a version by direction, by publish date (order-independent across platforms):
/// upgrade -> newest available; downgrade -> newest published strictly before the current version.
fn pick_directional(versions: &[UnifiedVersion], current_id: &str, downgrade: bool) -> Option<UnifiedVersion> {
    if !downgrade {
        return versions.iter().max_by(|a, b| a.date_published.cmp(&b.date_published)).cloned();
    }
    let current_date = versions.iter().find(|v| v.id == current_id)?.date_published.clone();
    versions.iter()
        .filter(|v| v.date_published < current_date)
        .max_by(|a, b| a.date_published.cmp(&b.date_published))
        .cloned()
}

pub fn pick_conflict_target(versions: &[UnifiedVersion], current_id: &str, downgrade: bool) -> Result<UnifiedVersion, SkipReason> {
    match pick_directional(versions, current_id, downgrade) {
        Some(v) if v.id != current_id => Ok(v),
        Some(_) => Err(SkipReason::UpToDate),
        None => Err(SkipReason::NoVersion),
    }
}

/// loader-compatible versions for a project on its platform (game-version filtering is done by the caller).
async fn unified_versions(platform: ModPlatform, project_id: &str, loader: &str) -> Result<Vec<UnifiedVersion>, CommandError> {
    let resp = unified_mod::get_mod_versions_unified(UnifiedModVersionsParams {
        source: platform,
        project_id: project_id.to_string(),
        loaders: Some(vec![loader.to_string()]),
        game_versions: None,
        limit: None,
        offset: None,
    }).await?;
    Ok(resp.versions)
}

async fn fitting_version(profile: &Profile, m: &Mod, want: Option<&str>) -> Result<Option<UnifiedVersion>, CommandError> {
    let Some((platform, project_id, _)) = mod_platform_ids(&m.source) else {
        return Ok(None);
    };
    let versions = unified_versions(platform, &project_id, profile.loader.as_str()).await?;
    Ok(pick_update_target(&versions, want, &profile.game_version).cloned())
}

async fn switch_on(state: &State, profile: &Profile, m: &Mod, action: &CrashActionDto) -> Result<ApplyOutcome, CommandError> {
    let pm = &state.profile_manager;
    let (profile_id, mod_id) = (profile.id, m.id);
    if !m.is_built_for(&profile.game_version) {
        if let Some(version) = fitting_version(profile, m, action.target_version.as_deref()).await? {
            pm.update_mod_to_unified_version(profile_id, mod_id, &version).await?;
            pm.set_mod_enabled(profile_id, mod_id, true).await?;
            return Ok(ApplyOutcome::Applied { fix: AppliedFix::Replace { profile_id, prev: m.clone() } });
        }
        if !m.targets_game_version(&profile.game_version) {
            return Ok(skip(&action.target, SkipReason::NoVersion));
        }
    }
    if m.enabled {
        return Ok(skip(&action.target, SkipReason::AlreadyEnabled));
    }
    pm.set_mod_enabled(profile_id, mod_id, true).await?;
    Ok(ApplyOutcome::Applied { fix: AppliedFix::Enable { profile_id, mod_id } })
}

enum VersionChange {
    Profile(ConflictRevert),
    Sync(SyncPinRevert),
}

async fn change_conflict_version(
    state: &State,
    profile: &Profile,
    target: &str,
    downgrade: bool,
) -> Result<Result<VersionChange, SkipReason>, CommandError> {
    let loader = profile.loader.as_str();
    let playable = |versions: Vec<UnifiedVersion>| -> Vec<UnifiedVersion> {
        versions.into_iter().filter(|v| v.game_versions.contains(&profile.game_version)).collect()
    };
    match find_target(state, profile, target).await? {
        None => Ok(Err(SkipReason::NotFound)),
        Some(Installed::Sync(entry)) => {
            let Some(current_id) = entry.version_id.clone() else { return Ok(Err(SkipReason::ManualUpdate)) };
            let Some((mod_id, versions)) = sync_mod_versions(&entry, loader).await? else {
                return Ok(Err(SkipReason::ManualUpdate));
            };
            let version = match pick_conflict_target(&playable(versions), &current_id, downgrade) {
                Ok(version) => version,
                Err(reason) => return Ok(Err(reason)),
            };
            Ok(Ok(VersionChange::Sync(pin_sync_version(state, profile, &entry, mod_id, &version.id).await?)))
        }
        Some(Installed::Profile(m)) => {
            let Some((platform, project_id, current_id)) = mod_platform_ids(&m.source) else {
                return Ok(Err(SkipReason::ManualUpdate));
            };
            let versions = unified_versions(platform, &project_id, loader).await?;
            let Some(prev) = versions.iter().find(|v| v.id == current_id).cloned() else {
                return Ok(Err(SkipReason::ManualUpdate));
            };
            let version = match pick_conflict_target(&playable(versions), &current_id, downgrade) {
                Ok(version) => version,
                Err(reason) => return Ok(Err(reason)),
            };
            state.profile_manager.update_mod_to_unified_version(profile.id, m.id, &version).await?;
            Ok(Ok(VersionChange::Profile(ConflictRevert { mod_id: m.id, prev })))
        }
    }
}

#[tauri::command]
pub async fn apply_crash_fix(profile_id: Uuid, action: CrashActionDto) -> Result<ApplyOutcome, CommandError> {
    let state = State::get().await?;
    let pm = &state.profile_manager;
    let profile = pm.get_profile(profile_id).await?;
    let loader = profile.loader.as_str().to_string();
    let mc = profile.game_version.clone();
    info!("[CrashFix] apply {}:{} on profile {}", action.action_type, action.target, profile_id);

    match action.action_type.as_str() {
        "disable_mod" => match plan_disable(&state, &profile, &action.target).await? {
            None => Ok(skip(&action.target, SkipReason::NotFound)),
            Some(plan) if plan.copies.is_empty() => Ok(skip(&action.target, SkipReason::AlreadyDisabled)),
            Some(DisablePlan { copies, dependents }) => {
                if !dependents.is_empty() {
                    info!("[CrashFix] also switching off what needs {}: {}", action.target, dependents.join(", "));
                }
                copies.switch_off(&state, profile_id).await?;
                Ok(ApplyOutcome::Applied { fix: AppliedFix::Disable { profile_id, copies } })
            }
        },

        "enable_mod" => match find_target(&state, &profile, &action.target).await? {
            Some(Installed::Profile(m)) => switch_on(&state, &profile, m, &action).await,
            Some(Installed::Sync(entry)) if entry.status == ProfileSyncModStatus::ExcludedHere => {
                Ok(ApplyOutcome::Applied { fix: switch_on_sync(&state, profile_id, &entry).await? })
            }
            Some(Installed::Sync(entry)) if !entry.is_switched_on() => Ok(skip(&action.target, SkipReason::Unsupported)),
            Some(_) => Ok(skip(&action.target, SkipReason::AlreadyEnabled)),
            None => Ok(skip(&action.target, SkipReason::NotFound)),
        },

        "update_loader" => {
            let target = match &action.target_version {
                Some(v) => v.clone(),
                None => return Ok(skip(&action.target, SkipReason::Unsupported)),
            };
            // Use the per-loader OVERRIDE (highest priority) — setting loader_version alone is
            // outranked by a pack policy or an existing override. Mirrors saveLoaderVersion.
            let loader_key = profile.loader.as_str().to_string();
            let s = &profile.settings;
            let prev_use_overwrite = s.use_overwrite_loader_version;
            let prev_legacy = s.overwrite_loader_version.clone();
            let prev_map = s.overwrite_loader_versions.get(&loader_key).cloned();

            let mut p = profile.clone();
            p.settings.use_overwrite_loader_version = true;
            p.settings.overwrite_loader_version = None;
            p.settings.overwrite_loader_versions.insert(loader_key.clone(), target);
            pm.update_profile(profile_id, p).await?;
            Ok(ApplyOutcome::Applied {
                fix: AppliedFix::Loader { profile_id, loader_key, prev_use_overwrite, prev_legacy, prev_map },
            })
        }

        "update_mod" => {
            let m = match find_target(&state, &profile, &action.target).await? {
                Some(Installed::Profile(m)) => m,
                Some(Installed::Sync(entry)) => {
                    let Some((mod_id, versions)) = sync_mod_versions(&entry, &loader).await? else {
                        return Ok(skip(&action.target, SkipReason::ManualUpdate));
                    };
                    let target = match pick_update_target(&versions, action.target_version.as_deref(), &mc) {
                        Some(v) if entry.version_id.as_deref() != Some(v.id.as_str()) => v,
                        Some(_) => return Ok(skip(&action.target, SkipReason::UpToDate)),
                        None => return Ok(skip(&action.target, SkipReason::NoVersion)),
                    };
                    let pin = pin_sync_version(&state, &profile, &entry, mod_id, &target.id).await?;
                    return Ok(ApplyOutcome::Applied {
                        fix: AppliedFix::Conflict { profile_id, mods: Vec::new(), sync_pins: vec![pin] },
                    });
                }
                None => {
                    let by_hand = !local_mods_of(local_mods::switched_on(profile_id).await?, &action.target).is_empty();
                    return Ok(skip(&action.target, if by_hand { SkipReason::ManualUpdate } else { SkipReason::NotFound }));
                }
            };
            // platform from the installed mod's source (Modrinth or CurseForge); skip local/url mods
            let (platform, project_id, current_id) = match mod_platform_ids(&m.source) {
                Some(t) => t,
                None => return Ok(skip(&action.target, SkipReason::ManualUpdate)),
            };
            let mod_id = m.id;
            let versions = unified_versions(platform, &project_id, &loader).await?;
            let target = match pick_update_target(&versions, action.target_version.as_deref(), &mc) {
                Some(v) if v.id != current_id => v.clone(),
                Some(_) => return Ok(skip(&action.target, SkipReason::UpToDate)),
                None => return Ok(skip(&action.target, SkipReason::NoVersion)),
            };
            // capture the current version so the update stays reversible
            let prev = match versions.iter().find(|v| v.id == current_id) {
                Some(v) => v.clone(),
                None => return Ok(skip(&action.target, SkipReason::ManualUpdate)),
            };
            pm.update_mod_to_unified_version(profile_id, mod_id, &target).await?;
            Ok(ApplyOutcome::Applied { fix: AppliedFix::Modver { profile_id, mod_id, prev } })
        }

        "install_mod" => {
            // a "missing" dep may actually be present but disabled -> re-enable instead of duplicating
            match find_target(&state, &profile, &action.target).await? {
                Some(Installed::Profile(m)) => return switch_on(&state, &profile, m, &action).await,
                Some(Installed::Sync(entry)) if entry.is_switched_on() => {
                    return Ok(skip(&action.target, SkipReason::AlreadyEnabled));
                }
                Some(Installed::Sync(entry)) if entry.status == ProfileSyncModStatus::ExcludedHere => {
                    return Ok(ApplyOutcome::Applied { fix: switch_on_sync(&state, profile_id, &entry).await? });
                }
                _ => {}
            }
            let v = match resolve_version(&action.target, &mc, &loader, action.target_version.as_deref()).await? {
                Some(v) => v,
                None => return Ok(skip(&action.target, SkipReason::NoVersion)),
            };
            if let Some(m) = installed_dependency(&profile, &v.project_id) {
                return switch_on(&state, &profile, m, &action).await;
            }
            let f = v.files.iter().find(|f| f.primary).or_else(|| v.files.first())
                .ok_or_else(|| AppError::Other(format!("Modrinth version {} has no file", v.id)))?;
            let payload = InstallContentPayload {
                content_name: Some(action.target.clone()),
                loaders: Some(vec![loader.clone()]),
                game_versions: Some(vec![mc.clone()]),
                ..InstallContentPayload::for_modrinth_mod(profile_id, &v, f)
            };
            pm.add_mod_from_payload(&payload, true).await?;
            // find the just-added instance to make the install reversible
            let fresh = pm.get_profile(profile_id).await?;
            match fresh.mods.iter().find(|m| matches!(&m.source, ModSource::Modrinth { version_id, .. } if *version_id == v.id)) {
                Some(m) => Ok(ApplyOutcome::Applied { fix: AppliedFix::Install { profile_id, new_mod_id: m.id } }),
                None => Ok(skip(&action.target, SkipReason::Unsupported)),
            }
        }

        "resolve_conflict" => {
            let targets = action.targets.clone().filter(|t| !t.is_empty()).unwrap_or_else(|| vec![action.target.clone()]);
            let downgrade = action.direction.as_deref() == Some("downgrade");
            let mut reverts: Vec<ConflictRevert> = Vec::new();
            let mut sync_pins: Vec<SyncPinRevert> = Vec::new();
            let mut unchanged: Vec<SkippedTarget> = Vec::new();
            for target in &targets {
                match change_conflict_version(&state, &profile, target, downgrade).await? {
                    Ok(VersionChange::Profile(revert)) => reverts.push(revert),
                    Ok(VersionChange::Sync(pin)) => sync_pins.push(pin),
                    Err(reason) => unchanged.push(skipped(target, reason)),
                }
            }
            if reverts.is_empty() && sync_pins.is_empty() {
                return Ok(ApplyOutcome::Skipped { mods: unchanged });
            }
            Ok(ApplyOutcome::Applied { fix: AppliedFix::Conflict { profile_id, mods: reverts, sync_pins } })
        }

        "enable_norisk_mod" | "disable_norisk_mod" => {
            let disabled = action.action_type == "disable_norisk_mod";
            let pack_id = match &profile.selected_norisk_pack_id {
                Some(p) => p.clone(),
                None => return Ok(skip(&action.target, SkipReason::NotFound)),
            };
            let identifier = NoriskModIdentifier {
                pack_id,
                mod_id: action.target.clone(),
                game_version: profile.game_version.clone(),
                loader: profile.loader.clone(),
            };
            let changed = pm.set_norisk_mod_statuses(profile_id, &[(identifier, !disabled)]).await?;
            let _ = state.event_state.trigger_profile_update(profile_id).await; // refresh NoRiskModsTab
            Ok(ApplyOutcome::Applied {
                fix: AppliedFix::NoriskMod { profile_id, changed },
            })
        }

        "switch_pack" => {
            let target = action.target.clone();
            let prev_pack_id = profile.selected_norisk_pack_id.clone();
            if prev_pack_id.as_deref() == Some(target.as_str()) {
                return Ok(skip(&target, SkipReason::AlreadyEnabled));
            }
            if !state.norisk_pack_manager.get_config().await.packs.contains_key(&target) {
                return Ok(skip(&target, SkipReason::Unsupported));
            }
            let mut p = profile.clone();
            p.selected_norisk_pack_id = Some(target);
            pm.update_profile(profile_id, p).await?;
            let _ = state.event_state.trigger_profile_update(profile_id).await;
            Ok(ApplyOutcome::Applied { fix: AppliedFix::Pack { profile_id, prev_pack_id } })
        }

        "repair_profile" => {
            crate::utils::repair_utils::repair_profile(profile_id).await?;
            let _ = state.event_state.trigger_profile_update(profile_id).await;
            Ok(ApplyOutcome::Applied { fix: AppliedFix::Repair { profile_id } })
        }

        other => Ok(skip(other, SkipReason::Unsupported)),
    }
}

#[tauri::command]
pub async fn revert_crash_fix(applied: AppliedFix) -> Result<(), CommandError> {
    let state = State::get().await?;
    let pm = &state.profile_manager;
    match applied {
        AppliedFix::Disable { profile_id, copies } => {
            copies.switch_on(&state, profile_id).await?;
        }
        AppliedFix::Enable { profile_id, mod_id } => {
            pm.set_mod_enabled(profile_id, mod_id, false).await?;
        }
        AppliedFix::NoriskMod { profile_id, changed } => {
            let previous: Vec<_> = changed.into_iter().map(|(identifier, enabled)| (identifier, !enabled)).collect();
            pm.set_norisk_mod_statuses(profile_id, &previous).await?;
            let _ = state.event_state.trigger_profile_update(profile_id).await; // refresh NoRiskModsTab
        }
        AppliedFix::Install { profile_id, new_mod_id } => {
            pm.delete_mod(profile_id, new_mod_id).await?;
        }
        AppliedFix::Loader { profile_id, loader_key, prev_use_overwrite, prev_legacy, prev_map } => {
            let mut p = pm.get_profile(profile_id).await?;
            p.settings.use_overwrite_loader_version = prev_use_overwrite;
            p.settings.overwrite_loader_version = prev_legacy;
            match prev_map {
                Some(v) => { p.settings.overwrite_loader_versions.insert(loader_key, v); }
                None => { p.settings.overwrite_loader_versions.remove(&loader_key); }
            }
            pm.update_profile(profile_id, p).await?;
        }
        AppliedFix::Modver { profile_id, mod_id, prev } => {
            pm.update_mod_to_unified_version(profile_id, mod_id, &prev).await?;
        }
        AppliedFix::Replace { profile_id, prev } => {
            let mut p = pm.get_profile(profile_id).await?;
            if let Some(m) = p.mods.iter_mut().find(|m| m.id == prev.id) {
                *m = prev;
                pm.update_profile(profile_id, p).await?;
            }
        }
        AppliedFix::Conflict { profile_id, mods, sync_pins } => {
            for r in mods {
                pm.update_mod_to_unified_version(profile_id, r.mod_id, &r.prev).await?;
            }
            for pin in sync_pins {
                pin.set(&state, pin.prev.clone()).await?;
            }
        }
        AppliedFix::EnableSync { profile_id, pack_id, mod_key } => {
            state.sync_pack_manager.set_profile_exclusions(profile_id, &[(pack_id, mod_key)], true).await?;
        }
        AppliedFix::Pack { profile_id, prev_pack_id } => {
            let mut p = pm.get_profile(profile_id).await?;
            p.selected_norisk_pack_id = prev_pack_id;
            pm.update_profile(profile_id, p).await?;
            let _ = state.event_state.trigger_profile_update(profile_id).await;
        }
        AppliedFix::Repair { profile_id } => {
            log::info!("Repair of profile {} is not revertible; nothing to undo.", profile_id);
        }
    }
    Ok(())
}
