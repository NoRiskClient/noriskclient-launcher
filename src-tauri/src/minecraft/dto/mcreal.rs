use crate::error::{AppError, Result};
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use uuid::Uuid;

const POST_ID_LENGTH: usize = 24;

#[derive(Debug, Clone, Copy, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum McRealFeed {
    Friends,
    Discovery,
    Partners,
}

impl McRealFeed {
    pub fn friends_only(self) -> bool {
        matches!(self, Self::Friends)
    }

    pub fn partners_only(self) -> bool {
        matches!(self, Self::Partners)
    }
}

#[derive(Debug, Clone, Copy, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum McRealSort {
    Newest,
    Oldest,
    MostLikes,
    MostDislikes,
    BestRating,
    Streak,
}

impl McRealSort {
    pub fn as_query(self) -> &'static str {
        match self {
            Self::Newest => "NEWEST",
            Self::Oldest => "OLDEST",
            Self::MostLikes => "MOST_LIKES",
            Self::MostDislikes => "MOST_DISLIKES",
            Self::BestRating => "BEST_RATING",
            Self::Streak => "STREAK",
        }
    }
}

#[derive(Debug, Clone, Copy, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum McRealImageSlot {
    Primary,
    Secondary,
}

impl McRealImageSlot {
    pub fn as_query(self) -> &'static str {
        match self {
            Self::Primary => "primary",
            Self::Secondary => "secondary",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct McRealId([u8; POST_ID_LENGTH]);

impl McRealId {
    pub fn parse(raw: &str) -> Result<Self> {
        let bytes = raw.as_bytes();
        if bytes.len() != POST_ID_LENGTH || !bytes.iter().all(|b| b.is_ascii_hexdigit()) {
            return Err(AppError::Other(format!("Invalid McReal id: {raw}")));
        }
        let mut id = [0u8; POST_ID_LENGTH];
        id.copy_from_slice(&bytes.to_ascii_lowercase());
        Ok(Self(id))
    }

    pub fn as_str(&self) -> &str {
        std::str::from_utf8(&self.0).unwrap_or_default()
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct WirePost {
    #[serde(rename = "_id")]
    id: String,
    author: Uuid,
    upload_date: String,
    upload_time: String,
    mc_real_date: String,
    mc_real_time: String,
    region: String,
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    server_ip: Option<String>,
    #[serde(default = "default_true")]
    friends_only: bool,
    #[serde(default)]
    media_types: HashMap<String, String>,
    #[serde(default)]
    status: String,
    #[serde(default)]
    comments: Vec<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct WireRating {
    is_positive: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct WirePostWithRating {
    post: WirePost,
    likes: i64,
    dislikes: i64,
    #[serde(default)]
    user_rating: Option<WireRating>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct WireStreak {
    #[serde(default)]
    days: i64,
    #[serde(default)]
    last_day: Option<String>,
}

#[derive(Deserialize)]
struct WireMcRealUser {
    region: String,
    #[serde(default)]
    streak: Option<WireStreak>,
}

#[derive(Deserialize)]
struct WirePunishment {
    reason: String,
    duration: String,
    timestamp: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct WireUserClient {
    user: WireMcRealUser,
    #[serde(default)]
    posts_with_rating: Vec<WirePostWithRating>,
    #[serde(default)]
    punishment: Option<WirePunishment>,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct McRealPost {
    pub id: String,
    pub author: Uuid,
    pub author_name: Option<String>,
    pub title: Option<String>,
    pub server_ip: Option<String>,
    pub friends_only: bool,
    pub region: String,
    pub upload_date: String,
    pub upload_time: String,
    pub mc_real_date: String,
    pub mc_real_time: String,
    pub has_video: bool,
    pub removed: bool,
    pub deleted: bool,
    pub likes: i64,
    pub dislikes: i64,
    pub my_vote: Option<bool>,
    pub comment_count: usize,
}

impl McRealPost {
    pub fn list_from_json(json: &str) -> serde_json::Result<Vec<Self>> {
        let posts: Vec<WirePostWithRating> = serde_json::from_str(json)?;
        Ok(posts.into_iter().map(Self::from).collect())
    }
}

impl From<WirePostWithRating> for McRealPost {
    fn from(wire: WirePostWithRating) -> Self {
        let has_video = wire.post.media_types.values().any(|kind| kind == "webm");
        Self {
            id: wire.post.id,
            author: wire.post.author,
            author_name: None,
            title: wire.post.title.filter(|title| !title.trim().is_empty()),
            server_ip: wire.post.server_ip,
            friends_only: wire.post.friends_only,
            region: wire.post.region,
            upload_date: wire.post.upload_date,
            upload_time: wire.post.upload_time,
            mc_real_date: wire.post.mc_real_date,
            mc_real_time: wire.post.mc_real_time,
            has_video,
            removed: wire.post.status == "REMOVED",
            deleted: wire.post.status == "DELETED",
            likes: wire.likes,
            dislikes: wire.dislikes,
            my_vote: wire.user_rating.map(|rating| rating.is_positive),
            comment_count: wire.post.comments.len(),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct McRealPunishment {
    pub reason: String,
    pub duration: String,
    pub since: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct McRealMe {
    pub region: String,
    pub streak_days: i64,
    pub todays_posts: Vec<McRealPost>,
    pub punishment: Option<McRealPunishment>,
}

impl McRealMe {
    pub fn from_json(json: &str, today: NaiveDate) -> serde_json::Result<Self> {
        Ok(Self::from_wire(serde_json::from_str(json)?, today))
    }

    fn from_wire(wire: WireUserClient, today: NaiveDate) -> Self {
        Self {
            region: wire.user.region,
            streak_days: wire
                .user
                .streak
                .map(|streak| current_streak(&streak, today))
                .unwrap_or(0),
            todays_posts: wire
                .posts_with_rating
                .into_iter()
                .map(McRealPost::from)
                .collect(),
            punishment: wire.punishment.map(|p| McRealPunishment {
                reason: p.reason,
                duration: p.duration,
                since: p.timestamp,
            }),
        }
    }
}

fn current_streak(streak: &WireStreak, today: NaiveDate) -> i64 {
    let still_running = streak
        .last_day
        .as_deref()
        .and_then(|day| NaiveDate::parse_from_str(day, "%Y-%m-%d").ok())
        .is_some_and(|last_day| last_day >= today.pred_opt().unwrap_or(today));
    if still_running {
        streak.days
    } else {
        0
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct WireProfile {
    #[serde(default)]
    pinned_posts: Vec<Option<WirePostWithRating>>,
    #[serde(default)]
    last_posts: Vec<Option<WirePostWithRating>>,
    #[serde(default)]
    first_join_time_stamp: i64,
    #[serde(default)]
    play_time: i64,
    #[serde(default)]
    login_streak: Option<WireStreak>,
    #[serde(default)]
    mc_real_streak: Option<WireStreak>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct McRealProfile {
    pub pinned: Vec<Option<McRealPost>>,
    pub recent: Vec<McRealPost>,
    pub member_since: Option<i64>,
    pub play_time_ms: i64,
    pub login_streak_days: i64,
    pub mcreal_streak_days: i64,
}

impl McRealProfile {
    pub fn from_json(json: &str, today: NaiveDate) -> serde_json::Result<Self> {
        let wire: WireProfile = serde_json::from_str(json)?;
        let streak = |streak: Option<WireStreak>| streak.map(|s| current_streak(&s, today)).unwrap_or(0);
        Ok(Self {
            pinned: wire.pinned_posts.into_iter().map(|slot| slot.map(McRealPost::from)).collect(),
            recent: wire
                .last_posts
                .into_iter()
                .flatten()
                .map(McRealPost::from)
                .filter(|post| !post.removed && !post.deleted)
                .collect(),
            member_since: Some(wire.first_join_time_stamp).filter(|stamp| *stamp > 0),
            play_time_ms: wire.play_time,
            login_streak_days: streak(wire.login_streak),
            mcreal_streak_days: streak(wire.mc_real_streak),
        })
    }

    pub fn posts_mut(&mut self) -> impl Iterator<Item = &mut McRealPost> {
        self.pinned.iter_mut().flatten().chain(self.recent.iter_mut())
    }
}

pub struct McRealImage {
    pub bytes: Vec<u8>,
    pub blurred: bool,
}

pub const COMMENT_MAX_CHARACTERS: usize = 150;
pub const REPORT_NOTE_MAX_CHARACTERS: usize = 200;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct WireComment {
    #[serde(rename = "_id")]
    id: String,
    post_id: String,
    author: Uuid,
    text: String,
    time: String,
    #[serde(default)]
    parent_comment_id: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct WireCommentWithRating {
    comment: WireComment,
    #[serde(default)]
    replies: i64,
    likes: i64,
    dislikes: i64,
    #[serde(default)]
    user_rating: Option<WireRating>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct WireCommentsHolder {
    single_total_comments: i64,
    total_comments: i64,
    comments: Vec<WireCommentWithRating>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct McRealComment {
    pub id: String,
    pub post_id: String,
    pub author: Uuid,
    pub author_name: Option<String>,
    pub text: String,
    pub time: String,
    pub parent_id: Option<String>,
    pub replies: i64,
    pub likes: i64,
    pub dislikes: i64,
    pub my_vote: Option<bool>,
}

impl McRealComment {
    pub fn from_json(json: &str) -> serde_json::Result<Self> {
        Ok(Self::from(serde_json::from_str::<WireCommentWithRating>(
            json,
        )?))
    }
}

impl From<WireCommentWithRating> for McRealComment {
    fn from(wire: WireCommentWithRating) -> Self {
        Self {
            id: wire.comment.id,
            post_id: wire.comment.post_id,
            author: wire.comment.author,
            author_name: None,
            text: wire.comment.text,
            time: wire.comment.time.chars().take(5).collect(),
            parent_id: wire.comment.parent_comment_id,
            replies: wire.replies,
            likes: wire.likes,
            dislikes: wire.dislikes,
            my_vote: wire.user_rating.map(|rating| rating.is_positive),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct McRealCommentPage {
    pub threads_total: i64,
    pub all_total: i64,
    pub comments: Vec<McRealComment>,
}

impl McRealCommentPage {
    pub fn from_json(json: &str) -> serde_json::Result<Self> {
        let wire: WireCommentsHolder = serde_json::from_str(json)?;
        Ok(Self {
            threads_total: wire.single_total_comments,
            all_total: wire.total_comments,
            comments: wire.comments.into_iter().map(McRealComment::from).collect(),
        })
    }
}

pub struct McRealCommentText(String);

impl McRealCommentText {
    pub fn parse(raw: &str) -> Result<Self> {
        let text = raw.trim();
        if text.is_empty() {
            return Err(AppError::Other(
                "A McReal comment needs some text".to_string(),
            ));
        }
        if text.chars().count() > COMMENT_MAX_CHARACTERS {
            return Err(AppError::Other(format!(
                "A McReal comment may have at most {COMMENT_MAX_CHARACTERS} characters"
            )));
        }
        Ok(Self(text.to_string()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Debug, Clone, Copy, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum McRealReportReason {
    Obscenity,
    HateSpeech,
    CopyrightInfringement,
    PrivacyViolation,
    SpamOrFraud,
    InappropriateForMinors,
    Other,
}

impl McRealReportReason {
    fn label(self) -> &'static str {
        match self {
            Self::Obscenity => "Obscenity",
            Self::HateSpeech => "Hate speech",
            Self::CopyrightInfringement => "Copyright infringement",
            Self::PrivacyViolation => "Privacy violation",
            Self::SpamOrFraud => "Spam or fraud",
            Self::InappropriateForMinors => "Inappropriate for minors",
            Self::Other => "Other",
        }
    }
}

const POST_REPORT_TYPE: &str =
    "gg.norisk.networking.model.moderation.reports.data.McRealPostReport";
const COMMENT_REPORT_TYPE: &str =
    "gg.norisk.networking.model.moderation.reports.data.McRealCommentReport";

pub struct McRealReport {
    accused: Uuid,
    post: McRealId,
    comment: Option<McRealId>,
    info: String,
}

impl McRealReport {
    pub fn new(
        accused: Uuid,
        post: McRealId,
        comment: Option<McRealId>,
        reasons: &[McRealReportReason],
        note: &str,
    ) -> Result<Self> {
        if reasons.is_empty() {
            return Err(AppError::Other(
                "A McReal report needs at least one reason".to_string(),
            ));
        }
        let note = note.trim();
        if note.chars().count() > REPORT_NOTE_MAX_CHARACTERS {
            return Err(AppError::Other(format!(
                "A McReal report note may have at most {REPORT_NOTE_MAX_CHARACTERS} characters"
            )));
        }
        let reasons = reasons
            .iter()
            .map(|reason| reason.label())
            .collect::<Vec<_>>()
            .join(", ");
        let info = if note.is_empty() {
            format!("Reasons: {reasons}")
        } else {
            format!("Reasons: {reasons}\nNote: {note}")
        };
        Ok(Self {
            accused,
            post,
            comment,
            info,
        })
    }

    pub fn body(&self) -> serde_json::Value {
        let mut body = serde_json::json!({
            "type": if self.comment.is_some() { COMMENT_REPORT_TYPE } else { POST_REPORT_TYPE },
            "accusedId": self.accused,
            "additionalInfo": self.info,
            "postId": self.post.as_str(),
        });
        if let Some(comment) = &self.comment {
            body["commentId"] = serde_json::Value::String(comment.as_str().to_string());
        }
        body
    }
}

pub trait McRealAuthored {
    fn author(&self) -> Uuid;
    fn set_author_name(&mut self, name: Option<String>);
}

impl McRealAuthored for McRealPost {
    fn author(&self) -> Uuid {
        self.author
    }

    fn set_author_name(&mut self, name: Option<String>) {
        self.author_name = name;
    }
}

impl McRealAuthored for McRealComment {
    fn author(&self) -> Uuid {
        self.author
    }

    fn set_author_name(&mut self, name: Option<String>) {
        self.author_name = name;
    }
}
