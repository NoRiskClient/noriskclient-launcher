use crate::{
    error::Result,
    minecraft::dto::norisk_user::NoRiskUserMinimal,
    utils::http_client::{nrc_delete, nrc_get, nrc_post},
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountDeletion {
    #[serde(default)]
    pub due_at: Option<i64>,
}

pub struct CoreApi;

impl CoreApi {
    pub fn new() -> Self {
        Self
    }

    pub fn get_api_base(is_experimental: bool) -> String {
        crate::utils::api_base::api_url(is_experimental, "core")
    }

    pub async fn get_minimal_user_info(
        &self,
        norisk_token: &str,
        target_uuid: &Uuid,
        requester_uuid: &Uuid,
        is_experimental: bool,
    ) -> Result<NoRiskUserMinimal> {
        let url = format!("{}/user/info/{}", Self::get_api_base(is_experimental), target_uuid);

        nrc_get(&url)
            .query(&[("uuid", requester_uuid.to_string())])
            .bearer(norisk_token)
            .json::<NoRiskUserMinimal>("Minimal user info")
            .await
    }

    fn deletion_url(is_experimental: bool) -> String {
        format!("{}/user/deletion", Self::get_api_base(is_experimental))
    }

    pub async fn account_deletion(token: &str, is_experimental: bool) -> Result<AccountDeletion> {
        nrc_get(Self::deletion_url(is_experimental)).bearer(token).json("Account deletion").await
    }

    pub async fn request_account_deletion(token: &str, is_experimental: bool) -> Result<AccountDeletion> {
        nrc_post(Self::deletion_url(is_experimental)).bearer(token).json("Request account deletion").await
    }

    pub async fn cancel_account_deletion(token: &str, is_experimental: bool) -> Result<AccountDeletion> {
        nrc_delete(Self::deletion_url(is_experimental)).bearer(token).json("Cancel account deletion").await
    }

    pub async fn get_minimal_users(
        &self,
        norisk_token: &str,
        target_uuids: &[Uuid],
        requester_uuid: &Uuid,
        is_experimental: bool,
    ) -> Result<Vec<NoRiskUserMinimal>> {
        let url = format!("{}/users/online", Self::get_api_base(is_experimental));

        nrc_post(&url)
            .query(&[("uuid", requester_uuid.to_string())])
            .bearer(norisk_token)
            .json_body(target_uuids)
            .json::<Vec<NoRiskUserMinimal>>("Minimal users")
            .await
    }
}

impl Default for CoreApi {
    fn default() -> Self {
        Self::new()
    }
}
