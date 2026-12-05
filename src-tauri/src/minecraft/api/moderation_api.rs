use crate::error::Result;
use crate::minecraft::api::norisk_api::NoRiskApi;
use crate::minecraft::dto::report::{BlockList, BlockedPlayer};
use crate::utils::http_client::{nrc_delete, nrc_get, nrc_post, nrc_put};
use uuid::Uuid;

pub const CHAT_MESSAGE_REPORT_PATH: &str = "/core/chat/moderation/report";
pub const PLAYER_REPORT_PATH: &str = "/core/player/moderation/report";

pub struct ModerationApi;

impl ModerationApi {
    pub async fn report(
        token: &str,
        account: &Uuid,
        is_experimental: bool,
        path: &str,
        body: &serde_json::Value,
    ) -> Result<()> {
        nrc_post(format!("{}{path}", NoRiskApi::get_api_base(is_experimental)))
            .bearer(token)
            .query(&[("uuid", account.to_string())])
            .json_body(body)
            .expect_success("Report")
            .await
    }

    fn blocks_url(is_experimental: bool) -> String {
        format!("{}/chat/blocks", NoRiskApi::get_api_base(is_experimental))
    }

    pub async fn blocked(token: &str, is_experimental: bool) -> Result<Vec<BlockedPlayer>> {
        let list: BlockList = nrc_get(Self::blocks_url(is_experimental))
            .bearer(token)
            .json("Blocked players")
            .await?;
        Ok(list.blocked)
    }

    pub async fn block(token: &str, is_experimental: bool, player: &Uuid) -> Result<()> {
        nrc_put(format!("{}/{player}", Self::blocks_url(is_experimental)))
            .bearer(token)
            .expect_success("Block player")
            .await
    }

    pub async fn unblock(token: &str, is_experimental: bool, player: &Uuid) -> Result<()> {
        nrc_delete(format!("{}/{player}", Self::blocks_url(is_experimental)))
            .bearer(token)
            .expect_success("Unblock player")
            .await
    }
}
