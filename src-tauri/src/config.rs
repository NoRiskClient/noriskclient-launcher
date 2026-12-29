use directories::ProjectDirs;
use once_cell::sync::Lazy;
use reqwest::{Client, ClientBuilder};
use std::path::{Path, PathBuf};
use std::sync::RwLock;
use std::time::Duration;

pub static LAUNCHER_DIRECTORY: Lazy<ProjectDirs> =
    Lazy::new(
        || match development_directory().and_then(ProjectDirs::from_path).or_else(|| ProjectDirs::from("gg", "norisk", "NoRiskClientV3")) {
            Some(proj_dirs) => proj_dirs,
            None => panic!("Failed to get application directory"),
        },
    );

pub fn development_directory() -> Option<PathBuf> {
    std::env::var_os("NRC_LAUNCHER_DIR").map(PathBuf::from).filter(|path| cfg!(debug_assertions) && path.is_absolute())
}

pub fn first_run_skipped() -> bool {
    skips_first_run(development_directory().as_deref(), std::env::var("NRC_SKIP_FIRST_RUN").ok().as_deref())
}

pub fn skips_first_run(development_directory: Option<&Path>, switch: Option<&str>) -> bool {
    development_directory.is_some() && switch == Some("1")
}

pub static CUSTOM_GAME_DIR_CACHE: Lazy<RwLock<Option<Option<PathBuf>>>> = 
    Lazy::new(|| RwLock::new(None));

static APP_USER_AGENT: &str = concat!(env!("CARGO_PKG_NAME"), "/", env!("CARGO_PKG_VERSION"), " (support@norisk.gg)");

pub const HTTP_CONNECT_TIMEOUT: Duration = Duration::from_secs(10);

const DOWNLOAD_STALL_TIMEOUT: Duration = Duration::from_secs(30);

/// HTTP Client with launcher agent
pub static HTTP_CLIENT: Lazy<Client> = Lazy::new(|| client_builder().build().unwrap_or_else(|_| Client::new()));

pub static DOWNLOAD_CLIENT: Lazy<Client> = Lazy::new(|| download_client(DOWNLOAD_STALL_TIMEOUT));

pub fn download_client(stall_timeout: Duration) -> Client {
    client_builder()
        .read_timeout(stall_timeout)
        .build()
        .unwrap_or_else(|_| Client::new())
}

fn client_builder() -> ClientBuilder {
    ClientBuilder::new().user_agent(APP_USER_AGENT).connect_timeout(HTTP_CONNECT_TIMEOUT)
}

// Extension trait for ProjectDirs to add meta_dir functionality
pub trait ProjectDirsExt {
    fn meta_dir(&self) -> PathBuf;
    fn root_dir(&self) -> PathBuf;
    fn libraries_dir(&self) -> PathBuf {
        self.meta_dir().join("libraries")
    }
}

impl ProjectDirsExt for ProjectDirs {
    fn meta_dir(&self) -> PathBuf {
        // Check cache first
        if let Ok(guard) = CUSTOM_GAME_DIR_CACHE.read() {
            if let Some(cached_value) = guard.as_ref() {
                if let Some(custom_dir) = cached_value {
                    return custom_dir.clone();
                }
            }
        }
        
        // Fallback to standard logic
        standard_meta_dir()
    }

    fn root_dir(&self) -> PathBuf {
        if cfg!(target_os = "windows") {
            // Windows: Alte Logik (wie sie war)
            self.data_dir().parent().unwrap().to_path_buf()
        } else {
            // macOS (und andere): Setze root_dir auf data_dir
            self.data_dir().to_path_buf()
        }
    }
}

/// Returns the standard meta directory (ignores custom directory setting)
/// Used for Java and other system components that need to stay in standard location due to macos...x
pub fn standard_meta_dir() -> PathBuf {
    if cfg!(target_os = "windows") {
        LAUNCHER_DIRECTORY.data_dir().parent().unwrap().join("meta")
    } else {
        LAUNCHER_DIRECTORY.data_dir().join("meta")
    }
}

/// Update the cached custom game directory
pub fn update_custom_game_dir(path: Option<PathBuf>) {
    if let Ok(mut guard) = CUSTOM_GAME_DIR_CACHE.write() {
        *guard = Some(path);
    }
}
