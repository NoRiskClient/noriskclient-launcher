pub mod fabric_installer;
pub mod forge_installer;
pub mod neoforge_installer;
pub mod patched_jar;
pub mod quilt_installer;

use crate::error::Result;
use crate::minecraft::api::fabric_api::FabricApi;
use crate::minecraft::api::forge_api::ForgeApi;
use crate::minecraft::api::neo_forge_api::NeoForgeApi;
use crate::minecraft::api::quilt_api::QuiltApi;
use crate::minecraft::downloads::mod_resolver::TargetMod;
use crate::state::profile_state::{ModLoader, Profile};
use crate::integrations::norisk_packs::NoriskModpacksConfig;
use async_trait::async_trait;
use fabric_installer::FabricInstaller;
use forge_installer::ForgeInstaller;
use log::warn;
use neoforge_installer::NeoForgeInstaller;
use quilt_installer::QuiltInstaller;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

pub const LATEST_LOADER_VERSION: &str = "latest";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResolvedLoaderVersion {
    pub version: Option<String>,
    pub reason: LoaderVersionReason,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LoaderVersionReason {
    ProfileDefault,
    NoriskPack,
    UserOverwrite,
    NotResolved,
}

pub struct ModloaderFactory;

impl ModloaderFactory {
    /// New per-loader map takes precedence over the legacy single-slot
    /// `overwrite_loader_version`. The legacy fallback is only consulted
    /// when the map is entirely empty — a "virgin" old profile that no
    /// new-code write has touched. Once any entry lands in the map, the
    /// legacy field is treated as stale (it may have been written for a
    /// different loader and we can't know which).
    pub fn user_overwrite(profile: &Profile) -> Option<&str> {
        if !profile.settings.use_overwrite_loader_version {
            return None;
        }
        let version = match profile.settings.overwrite_loader_versions.get(profile.loader.as_str()) {
            Some(v) => Some(v),
            None if profile.settings.overwrite_loader_versions.is_empty() => {
                profile.settings.overwrite_loader_version.as_ref()
            }
            None => None,
        };
        version.map(String::as_str).filter(|v| !v.is_empty())
    }

    /// Resolves the loader version to use for a profile, considering Norisk pack policies and user overrides
    pub async fn resolve_loader_version(
        profile: &Profile,
        minecraft_version: &str,
        norisk_pack_config: Option<&NoriskModpacksConfig>,
    ) -> ResolvedLoaderVersion {
        if profile.loader == ModLoader::Vanilla {
            return ResolvedLoaderVersion {
                version: None,
                reason: LoaderVersionReason::ProfileDefault,
            };
        }

        // 1. Check for user overwrite first (highest priority).
        if let Some(overwrite) = Self::user_overwrite(profile) {
            let version = if overwrite == LATEST_LOADER_VERSION {
                Self::fetch_latest_from_api(&profile.loader, minecraft_version, true).await
            } else {
                Some(overwrite.to_string())
            };
            if let Some(version) = version {
                return ResolvedLoaderVersion {
                    version: Some(version),
                    reason: LoaderVersionReason::UserOverwrite,
                };
            }
        }

        // 2. Check for Norisk pack policy (honors rollout alias)
        if let Some(selected_pack_id) = profile.effective_norisk_pack_id().await {
            if let Some(config) = norisk_pack_config {
                if let Ok(resolved_pack) = config.get_resolved_pack_definition(&selected_pack_id) {
                    if let Some(policy) = &resolved_pack.loader_policy {
                        let loader_key = profile.loader.as_str();
                        let mut resolved_version: Option<String> = None;
                        
                        // Helper to read version from a loader map
                        let get_ver = |m: &std::collections::HashMap<String, crate::integrations::norisk_packs::LoaderSpec>| {
                            m.get(loader_key).and_then(|s| s.version.clone())
                        };
                        
                        // 1) Exact MC version match
                        if let Some(loader_map) = policy.by_minecraft.get(minecraft_version) {
                            resolved_version = get_ver(loader_map);
                        }
                        
                        // 2) Wildcard pattern like "1.21.*"
                        if resolved_version.is_none() {
                            for (pat, loader_map) in &policy.by_minecraft {
                                if pat.ends_with(".*") {
                                    let prefix = &pat[..pat.len() - 2];
                                    if minecraft_version.starts_with(prefix) {
                                        resolved_version = get_ver(loader_map);
                                        if resolved_version.is_some() { break; }
                                    }
                                }
                            }
                        }
                        
                        // 3) Prefix match (e.g., "1.21")
                        if resolved_version.is_none() {
                            for (pat, loader_map) in &policy.by_minecraft {
                                if !pat.ends_with(".*") && minecraft_version.starts_with(pat) {
                                    resolved_version = get_ver(loader_map);
                                    if resolved_version.is_some() { break; }
                                }
                            }
                        }
                        
                        // 4) Default fallback
                        if resolved_version.is_none() {
                            resolved_version = policy
                                .default
                                .get(loader_key)
                                .and_then(|s| s.version.clone());
                        }

                        if let Some(version) = resolved_version {
                            return ResolvedLoaderVersion {
                                version: Some(version),
                                reason: LoaderVersionReason::NoriskPack,
                            };
                        }
                    }
                }
            }
        }

        // 3. Fall back to profile's default loader version
        if let Some(profile_version) = &profile.loader_version {
            if !profile_version.is_empty() {
                return ResolvedLoaderVersion {
                    version: Some(profile_version.clone()),
                    reason: LoaderVersionReason::ProfileDefault,
                };
            }
        }

        // 4. Auto-resolve from the loader's own API — fetch the latest
        // available version so the frontend always has a concrete string
        // to show instead of a useless "latest" placeholder. Reason stays
        // ProfileDefault because this is "what the system picked for you"
        // with no explicit override involved. Network failures fall through
        // to NotResolved.
        if let Some(auto) = Self::fetch_latest_from_api(&profile.loader, minecraft_version, false).await {
            return ResolvedLoaderVersion {
                version: Some(auto),
                reason: LoaderVersionReason::ProfileDefault,
            };
        }

        // 5. No version resolved (API unavailable, unsupported loader, …)
        ResolvedLoaderVersion {
            version: None,
            reason: LoaderVersionReason::NotResolved,
        }
    }

    /// Calls the live loader metadata API for `loader` + `mc_version` and
    /// returns the top (newest) entry formatted like the rest of the launcher
    /// stores it. Errors are swallowed with a warn-level log so the UI stays
    /// responsive.
    async fn fetch_latest_from_api(
        loader: &ModLoader,
        mc_version: &str,
        prefer_stable: bool,
    ) -> Option<String> {
        match Self::list_loader_versions(loader, mc_version).await {
            Ok(list) => list
                .iter()
                .find(|v| prefer_stable && v.ends_with(" (stable)"))
                .or(list.first())
                .cloned(),
            Err(e) => {
                warn!("Auto-resolve {}: {}", loader.as_str(), e);
                None
            }
        }
    }

    pub async fn list_loader_versions(
        loader: &ModLoader,
        mc_version: &str,
    ) -> Result<Vec<String>> {
        let tagged = |version: &str, stable: bool| {
            if stable {
                format!("{} (stable)", version)
            } else {
                version.to_string()
            }
        };
        Ok(match loader {
            ModLoader::Fabric => FabricApi::new()
                .get_loader_versions(mc_version)
                .await?
                .iter()
                .map(|v| tagged(&v.loader.version, v.loader.stable))
                .collect(),
            ModLoader::Quilt => QuiltApi::new()
                .get_loader_versions(mc_version)
                .await?
                .iter()
                .map(|v| tagged(&v.loader.version, v.loader.stable))
                .collect(),
            ModLoader::Forge => ForgeApi::new()
                .get_all_versions()
                .await?
                .get_versions_for_minecraft(mc_version),
            ModLoader::NeoForge => NeoForgeApi::new()
                .get_all_versions()
                .await?
                .get_versions_for_minecraft(mc_version),
            ModLoader::Vanilla => Vec::new(),
        })
    }

    pub fn create_installer_with_config(
        modloader: &ModLoader,
        java_path: PathBuf,
        concurrent_downloads: usize,
    ) -> Box<dyn ModloaderInstaller> {
        match modloader {
            ModLoader::Fabric => {
                let mut installer = FabricInstaller::new();
                installer.set_concurrent_downloads(concurrent_downloads);
                Box::new(installer)
            }
            ModLoader::Quilt => {
                let mut installer = QuiltInstaller::new();
                installer.set_concurrent_downloads(concurrent_downloads);
                Box::new(installer)
            }
            ModLoader::Forge => {
                let mut installer = ForgeInstaller::new(java_path);
                installer.set_concurrent_downloads(concurrent_downloads);
                Box::new(installer)
            }
            ModLoader::NeoForge => {
                let mut installer = NeoForgeInstaller::new(java_path);
                installer.set_concurrent_downloads(concurrent_downloads);
                Box::new(installer)
            }
            ModLoader::Vanilla => Box::new(VanillaInstaller),
        }
    }
}

#[async_trait]
pub trait ModloaderInstaller: Send {
    async fn install(&self, version_id: &str, profile: &Profile) -> Result<ModloaderInstallResult>;
}

#[async_trait]
impl ModloaderInstaller for FabricInstaller {
    async fn install(&self, version_id: &str, profile: &Profile) -> Result<ModloaderInstallResult> {
        let libraries = self.install(version_id, profile).await?;
        // Get the latest fabric version to set the main class
        let fabric_api = crate::minecraft::api::fabric_api::FabricApi::new();
        let fabric_version = match &profile.loader_version {
            Some(version_str) if !version_str.is_empty() => {
                let target_version = version_str.trim_end_matches(" (stable)").trim();
                let all_versions = fabric_api.get_loader_versions(version_id).await?;
                match all_versions
                    .into_iter()
                    .find(|v| v.loader.version == target_version)
                {
                    Some(found) => found,
                    None => fabric_api.get_latest_stable_version(version_id).await?,
                }
            }
            _ => fabric_api.get_latest_stable_version(version_id).await?,
        };

        Ok(ModloaderInstallResult {
            libraries,
            main_class: Some(self.get_main_class(&fabric_version)),
            jvm_args: None,
            game_args: None,
            minecraft_arguments: None,
            custom_client_path: None,
            copied_mods: Vec::new(),
        })
    }
}

#[async_trait]
impl ModloaderInstaller for QuiltInstaller {
    async fn install(&self, version_id: &str, profile: &Profile) -> Result<ModloaderInstallResult> {
        let libraries = self.install(version_id, profile).await?;
        // Get the latest quilt version to set the main class
        let quilt_api = crate::minecraft::api::quilt_api::QuiltApi::new();
        let quilt_version = match &profile.loader_version {
            Some(version_str) if !version_str.is_empty() => {
                let target_version = version_str.trim_end_matches(" (stable)").trim();
                let all_versions = quilt_api.get_loader_versions(version_id).await?;
                match all_versions
                    .into_iter()
                    .find(|v| v.loader.version == target_version)
                {
                    Some(found) => found,
                    None => quilt_api.get_latest_stable_version(version_id).await?,
                }
            }
            _ => quilt_api.get_latest_stable_version(version_id).await?,
        };

        Ok(ModloaderInstallResult {
            libraries,
            main_class: Some(self.get_main_class(&quilt_version)),
            jvm_args: None,
            game_args: None,
            minecraft_arguments: None,
            custom_client_path: None,
            copied_mods: Vec::new(),
        })
    }
}

#[async_trait]
impl ModloaderInstaller for ForgeInstaller {
    async fn install(&self, version_id: &str, profile: &Profile) -> Result<ModloaderInstallResult> {
        let result = self.install(version_id, profile).await?;

        Ok(ModloaderInstallResult {
            libraries: result.libraries,
            main_class: Some(result.main_class),
            jvm_args: Some(result.jvm_args),
            game_args: Some(result.game_args),
            minecraft_arguments: result.minecraft_arguments,
            custom_client_path: result.custom_client_path,
            copied_mods: result.copied_mods,
        })
    }
}

#[async_trait]
impl ModloaderInstaller for NeoForgeInstaller {
    async fn install(&self, version_id: &str, profile: &Profile) -> Result<ModloaderInstallResult> {
        let result = self.install(version_id, profile).await?;

        Ok(ModloaderInstallResult {
            libraries: result.libraries,
            main_class: Some(result.main_class),
            jvm_args: Some(result.jvm_args),
            game_args: Some(result.game_args),
            minecraft_arguments: result.minecraft_arguments,
            custom_client_path: result.custom_client_path,
            copied_mods: Vec::new(),
        })
    }
}

struct VanillaInstaller;

#[async_trait]
impl ModloaderInstaller for VanillaInstaller {
    async fn install(
        &self,
        _version_id: &str,
        _profile: &Profile,
    ) -> Result<ModloaderInstallResult> {
        // Nothing to install for vanilla
        Ok(ModloaderInstallResult {
            libraries: Vec::new(),
            main_class: None, // Will use the vanilla main class from the version JSON
            jvm_args: None,
            game_args: None,
            minecraft_arguments: None,
            custom_client_path: None,
            copied_mods: Vec::new(),
        })
    }
}

pub struct ModloaderInstallResult {
    pub libraries: Vec<PathBuf>,
    pub main_class: Option<String>,
    pub jvm_args: Option<Vec<String>>,
    pub game_args: Option<Vec<String>>,
    pub minecraft_arguments: Option<String>,
    pub custom_client_path: Option<PathBuf>,
    pub copied_mods: Vec<TargetMod>,
}
