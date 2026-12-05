use crate::config::{ProjectDirsExt, LAUNCHER_DIRECTORY};
use crate::error::Result;
use crate::minecraft::dto::mcreal::{McRealId, McRealImage, McRealImageSlot};
use std::path::{Path, PathBuf};
use uuid::Uuid;

pub struct McRealImageCache {
    dir: PathBuf,
}

impl McRealImageCache {
    pub fn new(root: &Path, account: Uuid, is_experimental: bool) -> Self {
        let environment = if is_experimental {
            "staging"
        } else {
            "production"
        };
        Self {
            dir: root.join(environment).join(account.simple().to_string()),
        }
    }

    pub fn for_account(account: Uuid, is_experimental: bool) -> Self {
        Self::new(
            &LAUNCHER_DIRECTORY.meta_dir().join("mcreal_cache"),
            account,
            is_experimental,
        )
    }

    fn file(&self, post: &McRealId, slot: McRealImageSlot, blurred: bool) -> PathBuf {
        let suffix = if blurred { "_blurred" } else { "" };
        self.dir.join(format!(
            "{}_{}{}.webp",
            post.as_str(),
            slot.as_query(),
            suffix
        ))
    }

    pub async fn clear_image(&self, post: &McRealId, slot: McRealImageSlot) -> Option<PathBuf> {
        let path = self.file(post, slot, false);
        tokio::fs::try_exists(&path)
            .await
            .unwrap_or(false)
            .then_some(path)
    }

    pub async fn store(
        &self,
        post: &McRealId,
        slot: McRealImageSlot,
        image: &McRealImage,
    ) -> Result<PathBuf> {
        let path = self.file(post, slot, image.blurred);
        tokio::fs::create_dir_all(&self.dir).await?;
        tokio::fs::write(&path, &image.bytes).await?;
        Ok(path)
    }
}
