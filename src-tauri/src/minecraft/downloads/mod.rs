pub mod accepted_missing_files;
pub mod copied_mods;
pub mod duplicate_mods;
pub mod fabric_libraries_download;
pub mod forge_libraries_download;
pub mod java_download;
pub mod java_runtime_check;
pub mod loader_installer_download;
pub mod logging_config_download;
pub mod mc_assets_download;
pub mod mc_client_download;
pub mod mc_libraries_download;
pub mod mc_natives_download;
pub mod mod_conflicts;
pub mod mod_downloader;
pub mod mod_resolver;
pub mod named_assets;
pub mod neo_forge_libraries_download;
pub mod norisk_asset_bucket;
pub mod norisk_assets_download;
pub mod norisk_natives_download;
pub mod norisk_pack_downloader;
pub mod profile_mod_links;
pub mod quilt_libraries_download;
pub mod switched_off_mods;

use crate::config::{ProjectDirsExt, LAUNCHER_DIRECTORY};
use crate::utils::verified_files;

pub async fn check_files_again_on_next_start() {
    mc_client_download::MinecraftClientDownloadService::check_again_on_next_start().await;
    java_download::JavaDownloadService::check_again_on_next_start().await;
    verified_files::forget_in(&LAUNCHER_DIRECTORY.libraries_dir()).await;
    verified_files::forget_in(&LAUNCHER_DIRECTORY.meta_dir().join(mod_downloader::MOD_CACHE_DIR_NAME)).await;
}

pub use forge_libraries_download::*;
pub use logging_config_download::MinecraftLoggingDownloadService;
pub use mod_downloader::ModDownloadService;
pub use loader_installer_download::{LoaderInstallerDownloadService, FORGE_INSTALLER, NEOFORGE_INSTALLER};
pub use neo_forge_libraries_download::*;
pub use norisk_pack_downloader::NoriskPackDownloadService;
