use crate::config::{ProjectDirsExt, LAUNCHER_DIRECTORY};
use crate::error::{AppError, Result};
use crate::state::post_init::PostInitializationHandler;
use crate::state::skin_state::MinecraftSkin;
use crate::utils::mc_utils::{fetch_skin_base64_for_uuid, normalize_uuid, skin_pixels};
use crate::utils::file_utils::read_file_content_lossy;
use async_trait::async_trait;
use log::{debug, error, info, trace, warn};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use tokio::fs;
use tokio::sync::{Mutex, OnceCell, RwLock};

const ACTIVE_SKINS_FILENAME: &str = "active_skins.json";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActiveSkin {
    pub uuid: String,
    pub base64_data: String,
    pub variant: String,
    #[serde(default)]
    pub source: String,
    #[serde(default = "chrono::Utc::now")]
    pub updated_at: chrono::DateTime<chrono::Utc>,
}

impl ActiveSkin {
    pub fn matching_ids(&self, skins: &[MinecraftSkin]) -> Vec<String> {
        let Some(active_pixels) = skin_pixels(&self.base64_data) else {
            return Vec::new();
        };
        skins
            .iter()
            .filter(|skin| skin.variant == self.variant)
            .filter(|skin| skin_pixels(&skin.base64_data).as_ref() == Some(&active_pixels))
            .map(|skin| skin.id.clone())
            .collect()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ActiveSkinDatabase {
    #[serde(default)]
    pub skins: HashMap<String, ActiveSkin>,
}

pub struct ActiveSkinManager {
    db: Arc<RwLock<ActiveSkinDatabase>>,
    path: PathBuf,
    save_lock: Mutex<()>,
    loaded: OnceCell<()>,
}

impl ActiveSkinManager {
    pub fn new(path: PathBuf) -> Result<Self> {
        trace!("ActiveSkinManager: Initializing with path: {:?}", path);
        Ok(Self {
            db: Arc::new(RwLock::new(ActiveSkinDatabase::default())),
            path,
            save_lock: Mutex::new(()),
            loaded: OnceCell::new(),
        })
    }

    async fn ensure_loaded(&self) -> Result<()> {
        self.loaded.get_or_try_init(|| self.load_internal()).await?;
        Ok(())
    }

    async fn load_internal(&self) -> Result<()> {
        if !self.path.exists() {
            info!("Active skins file not found, using empty database");
            self.save().await?;
            return Ok(());
        }

        let data = read_file_content_lossy(&self.path).await?;
        match serde_json::from_str::<ActiveSkinDatabase>(&data) {
            Ok(loaded) => {
                info!(
                    "Successfully loaded active skins database with {} entries",
                    loaded.skins.len()
                );
                *self.db.write().await = loaded;
            }
            Err(e) => {
                error!("Failed to parse active skins file: {}", e);
                warn!("Using empty active skins database and saving it");
                self.save().await?;
            }
        }
        Ok(())
    }

    async fn save(&self) -> Result<()> {
        let _guard = self.save_lock.lock().await;
        if let Some(parent) = self.path.parent() {
            if !parent.exists() {
                fs::create_dir_all(parent).await.map_err(AppError::file_access(parent))?;
            }
        }
        let data = serde_json::to_string_pretty(&*self.db.read().await)?;
        fs::write(&self.path, data).await.map_err(AppError::file_access(&self.path))?;
        debug!("Saved active skins database to: {:?}", self.path);
        Ok(())
    }

    pub async fn get(&self, uuid: &str) -> Option<ActiveSkin> {
        if let Err(e) = self.ensure_loaded().await {
            warn!("Failed to load active skins database: {}", e);
        }
        self.db.read().await.skins.get(&normalize_uuid(uuid)).cloned()
    }

    pub async fn set(&self, uuid: &str, base64_data: String, variant: String, source: &str) -> Result<bool> {
        self.ensure_loaded().await?;
        let key = normalize_uuid(uuid);
        let changed = {
            let db = self.db.read().await;
            db.skins
                .get(&key)
                .map_or(true, |existing| existing.base64_data != base64_data)
        };

        let record = ActiveSkin {
            uuid: key.clone(),
            base64_data,
            variant,
            source: source.to_string(),
            updated_at: chrono::Utc::now(),
        };

        self.db.write().await.skins.insert(key, record);
        self.save().await?;
        Ok(changed)
    }

    pub async fn reconcile(&self, uuid: &str) -> Result<bool> {
        debug!("ActiveSkinManager: reconciling skin for UUID {}", uuid);
        let (base64, variant) = fetch_skin_base64_for_uuid(uuid).await?;
        self.set(uuid, base64, variant.to_string(), "reconciled").await
    }
}

#[async_trait]
impl PostInitializationHandler for ActiveSkinManager {
    async fn on_state_ready(&self, _app_handle: Arc<tauri::AppHandle>) -> Result<()> {
        trace!("ActiveSkinManager: on_state_ready called. Loading active skins...");
        self.ensure_loaded().await?;
        Ok(())
    }
}

pub fn default_active_skins_path() -> PathBuf {
    LAUNCHER_DIRECTORY.root_dir().join(ACTIVE_SKINS_FILENAME)
}
