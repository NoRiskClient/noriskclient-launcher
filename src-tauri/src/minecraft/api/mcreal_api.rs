use crate::error::{AppError, Result};
use crate::minecraft::api::norisk_api::NoRiskApi;
use crate::minecraft::dto::mcreal::{
    McRealComment, McRealCommentPage, McRealCommentText, McRealFeed, McRealId, McRealImage,
    McRealImageSlot, McRealMe, McRealPost, McRealProfile, McRealReport, McRealSort,
};
use crate::utils::http_client::{nrc_delete, nrc_get, nrc_post};
use uuid::Uuid;

pub struct McRealApi;

impl McRealApi {
    fn url(is_experimental: bool, path: &str) -> String {
        format!(
            "{}/mcreal{}",
            NoRiskApi::get_api_base(is_experimental),
            path
        )
    }

    pub async fn profile(
        token: &str,
        account: &Uuid,
        is_experimental: bool,
        player: &Uuid,
    ) -> Result<McRealProfile> {
        let json = nrc_get(Self::url(is_experimental, &format!("/user/profile/{player}")))
            .bearer(token)
            .query(&[("uuid", account.to_string())])
            .text("McReal profile")
            .await?;
        Ok(McRealProfile::from_json(&json, chrono::Local::now().date_naive())?)
    }

    pub async fn me(
        token: &str,
        account: &Uuid,
        is_experimental: bool,
        zone_id: &str,
    ) -> Result<McRealMe> {
        let json = nrc_get(Self::url(is_experimental, "/user"))
            .bearer(token)
            .query(&[
                ("uuid", account.to_string()),
                ("zoneId", zone_id.to_string()),
            ])
            .text("McReal user")
            .await?;
        Ok(McRealMe::from_json(
            &json,
            chrono::Local::now().date_naive(),
        )?)
    }

    pub async fn feed(
        token: &str,
        account: &Uuid,
        is_experimental: bool,
        feed: McRealFeed,
        sort: McRealSort,
        page: u32,
    ) -> Result<Vec<McRealPost>> {
        let json = nrc_get(Self::url(is_experimental, "/posts"))
            .bearer(token)
            .query(&[
                ("uuid", account.to_string()),
                ("friendsOnly", feed.friends_only().to_string()),
                ("partnersOnly", feed.partners_only().to_string()),
                ("page", page.to_string()),
                ("sort", sort.as_query().to_string()),
            ])
            .text("McReal feed")
            .await?;
        Ok(McRealPost::list_from_json(&json)?)
    }

    pub async fn image(
        token: &str,
        account: &Uuid,
        is_experimental: bool,
        post_id: &McRealId,
        slot: McRealImageSlot,
    ) -> Result<McRealImage> {
        let response = nrc_get(Self::url(
            is_experimental,
            &format!("/post/{}/image", post_id.as_str()),
        ))
        .bearer(token)
        .query(&[
            ("uuid", account.to_string()),
            ("type", slot.as_query().to_string()),
        ])
        .send("McReal image")
        .await?;
        if !response.status().is_success() {
            return Err(AppError::Other(format!(
                "McReal image request failed with {}",
                response.status()
            )));
        }
        let blurred = response
            .headers()
            .get(reqwest::header::CONTENT_DISPOSITION)
            .and_then(|value| value.to_str().ok())
            .is_some_and(|value| value.contains("blurred"));
        let bytes = response
            .bytes()
            .await
            .map_err(|e| AppError::Other(format!("Failed to read McReal image: {e}")))?
            .to_vec();
        Ok(McRealImage { bytes, blurred })
    }

    async fn rate(
        token: &str,
        url: String,
        target: [(&str, String); 2],
        vote: Option<bool>,
        what: &str,
    ) -> Result<()> {
        match vote {
            Some(positive) => {
                nrc_post(url)
                    .bearer(token)
                    .query(&target)
                    .query(&[("isPositive", positive.to_string())])
                    .expect_success(what)
                    .await
            }
            None => {
                nrc_delete(url)
                    .bearer(token)
                    .query(&target)
                    .expect_success(what)
                    .await
            }
        }
    }

    pub async fn vote_post(
        token: &str,
        account: &Uuid,
        is_experimental: bool,
        post: &McRealId,
        vote: Option<bool>,
    ) -> Result<()> {
        let target = [
            ("uuid", account.to_string()),
            ("postId", post.as_str().to_string()),
        ];
        Self::rate(
            token,
            Self::url(is_experimental, "/post/rate"),
            target,
            vote,
            "McReal post vote",
        )
        .await
    }

    pub async fn delete_post(
        token: &str,
        account: &Uuid,
        is_experimental: bool,
        post: &McRealId,
    ) -> Result<()> {
        nrc_delete(Self::url(
            is_experimental,
            &format!("/post/{}", post.as_str()),
        ))
        .bearer(token)
        .query(&[("uuid", account.to_string())])
        .expect_success("McReal post deletion")
        .await
    }

    fn comment_query(
        account: &Uuid,
        post: &McRealId,
        thread: Option<&McRealId>,
        extra: (&'static str, String),
    ) -> Vec<(&'static str, String)> {
        let mut query = vec![
            ("uuid", account.to_string()),
            ("postId", post.as_str().to_string()),
            extra,
        ];
        query.extend(thread.map(|thread| ("parentCommentId", thread.as_str().to_string())));
        query
    }

    pub async fn comments(
        token: &str,
        account: &Uuid,
        is_experimental: bool,
        post: &McRealId,
        page: u32,
        thread: Option<&McRealId>,
    ) -> Result<McRealCommentPage> {
        let query = Self::comment_query(account, post, thread, ("page", page.to_string()));
        let json = nrc_get(Self::url(is_experimental, "/comments"))
            .bearer(token)
            .query(&query)
            .text("McReal comments")
            .await?;
        Ok(McRealCommentPage::from_json(&json)?)
    }

    pub async fn add_comment(
        token: &str,
        account: &Uuid,
        is_experimental: bool,
        post: &McRealId,
        text: &McRealCommentText,
        thread: Option<&McRealId>,
    ) -> Result<McRealComment> {
        let query = Self::comment_query(account, post, thread, ("text", text.as_str().to_string()));
        let json = nrc_post(Self::url(is_experimental, "/comments"))
            .bearer(token)
            .query(&query)
            .text("McReal comment")
            .await?;
        Ok(McRealComment::from_json(&json)?)
    }

    pub async fn delete_comment(
        token: &str,
        account: &Uuid,
        is_experimental: bool,
        comment: &McRealId,
    ) -> Result<()> {
        nrc_delete(Self::url(is_experimental, "/comments"))
            .bearer(token)
            .query(&[
                ("uuid", account.to_string()),
                ("commentId", comment.as_str().to_string()),
            ])
            .expect_success("McReal comment deletion")
            .await
    }

    pub async fn vote_comment(
        token: &str,
        account: &Uuid,
        is_experimental: bool,
        comment: &McRealId,
        vote: Option<bool>,
    ) -> Result<()> {
        let target = [
            ("uuid", account.to_string()),
            ("commentId", comment.as_str().to_string()),
        ];
        Self::rate(
            token,
            Self::url(is_experimental, "/comments/rating"),
            target,
            vote,
            "McReal comment vote",
        )
        .await
    }

    pub async fn report(
        token: &str,
        account: &Uuid,
        is_experimental: bool,
        report: &McRealReport,
    ) -> Result<()> {
        nrc_post(Self::url(is_experimental, "/moderation/report"))
            .bearer(token)
            .query(&[("uuid", account.to_string())])
            .json_body(&report.body())
            .expect_success("McReal report")
            .await
    }
}
