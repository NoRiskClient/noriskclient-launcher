use crate::commands::request_context::{account_ctx, AccountCtx};
use crate::error::CommandError;
use crate::minecraft::api::mc_api::MinecraftApiService;
use crate::minecraft::api::mcreal_api::McRealApi;
use crate::minecraft::dto::mcreal::{
    McRealAuthored, McRealComment, McRealCommentPage, McRealCommentText, McRealFeed, McRealId,
    McRealImageSlot, McRealMe, McRealPost, McRealProfile, McRealReport, McRealReportReason, McRealSort,
};
use crate::state::state_manager::State;
use crate::utils::mcreal_image_cache::McRealImageCache;
use crate::utils::player_names::{resolve_player_names, NoRiskPlayerNames};
use serde::Serialize;
use uuid::Uuid;

async fn name_authors<'a, T: McRealAuthored + 'a>(
    ctx: &AccountCtx,
    requester: Uuid,
    items: impl IntoIterator<Item = &'a mut T>,
) -> Result<(), CommandError> {
    let mut items: Vec<&mut T> = items.into_iter().collect();
    let authors: Vec<Uuid> = items.iter().map(|item| item.author()).collect();
    let state = State::get().await?;
    let names = resolve_player_names(
        &state.content_cache,
        &authors,
        &NoRiskPlayerNames { ctx, requester },
    )
    .await;
    for item in &mut items {
        let name = names.get(&item.author()).cloned();
        item.set_author_name(name);
    }
    Ok(())
}

async fn with_author_names<T: McRealAuthored>(
    ctx: &AccountCtx,
    requester: Uuid,
    mut items: Vec<T>,
) -> Result<Vec<T>, CommandError> {
    name_authors(ctx, requester, items.iter_mut()).await?;
    Ok(items)
}

fn parse_optional_id(raw: Option<String>) -> Result<Option<McRealId>, CommandError> {
    Ok(raw.as_deref().map(McRealId::parse).transpose()?)
}

#[tauri::command(rename_all = "camelCase")]
pub async fn mcreal_get_me(zone_id: String) -> Result<McRealMe, CommandError> {
    let ctx = account_ctx(None).await?;
    let account = ctx.account()?;
    let mut me = McRealApi::me(&ctx.token, &account, ctx.is_experimental, &zone_id).await?;
    me.todays_posts = with_author_names(&ctx, account, me.todays_posts).await?;
    Ok(me)
}

#[tauri::command(rename_all = "camelCase")]
pub async fn mcreal_get_feed(
    feed: McRealFeed,
    sort: McRealSort,
    page: u32,
) -> Result<Vec<McRealPost>, CommandError> {
    let ctx = account_ctx(None).await?;
    let account = ctx.account()?;
    let posts =
        McRealApi::feed(&ctx.token, &account, ctx.is_experimental, feed, sort, page).await?;
    with_author_names(&ctx, account, posts).await
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct McRealImageFile {
    pub path: String,
    pub blurred: bool,
}

#[tauri::command(rename_all = "camelCase")]
pub async fn mcreal_get_post_image(
    post_id: String,
    slot: McRealImageSlot,
) -> Result<McRealImageFile, CommandError> {
    let post_id = McRealId::parse(&post_id)?;
    let ctx = account_ctx(None).await?;
    let account = ctx.account()?;
    let cache = McRealImageCache::for_account(account, ctx.is_experimental);

    if let Some(path) = cache.clear_image(&post_id, slot).await {
        return Ok(McRealImageFile {
            path: path.to_string_lossy().into_owned(),
            blurred: false,
        });
    }

    let image = McRealApi::image(&ctx.token, &account, ctx.is_experimental, &post_id, slot).await?;
    let path = cache.store(&post_id, slot, &image).await?;
    Ok(McRealImageFile {
        path: path.to_string_lossy().into_owned(),
        blurred: image.blurred,
    })
}

#[tauri::command(rename_all = "camelCase")]
pub async fn mcreal_vote_post(post_id: String, vote: Option<bool>) -> Result<(), CommandError> {
    let post = McRealId::parse(&post_id)?;
    let ctx = account_ctx(None).await?;
    Ok(McRealApi::vote_post(
        &ctx.token,
        &ctx.account()?,
        ctx.is_experimental,
        &post,
        vote,
    )
    .await?)
}

#[tauri::command(rename_all = "camelCase")]
pub async fn mcreal_delete_post(post_id: String) -> Result<(), CommandError> {
    let post = McRealId::parse(&post_id)?;
    let ctx = account_ctx(None).await?;
    Ok(McRealApi::delete_post(&ctx.token, &ctx.account()?, ctx.is_experimental, &post).await?)
}

#[tauri::command(rename_all = "camelCase")]
pub async fn mcreal_get_comments(
    post_id: String,
    page: u32,
    thread_id: Option<String>,
) -> Result<McRealCommentPage, CommandError> {
    let post = McRealId::parse(&post_id)?;
    let thread = parse_optional_id(thread_id)?;
    let ctx = account_ctx(None).await?;
    let account = ctx.account()?;
    let mut page = McRealApi::comments(
        &ctx.token,
        &account,
        ctx.is_experimental,
        &post,
        page,
        thread.as_ref(),
    )
    .await?;
    page.comments = with_author_names(&ctx, account, page.comments).await?;
    Ok(page)
}

#[tauri::command(rename_all = "camelCase")]
pub async fn mcreal_add_comment(
    post_id: String,
    text: String,
    thread_id: Option<String>,
) -> Result<McRealComment, CommandError> {
    let post = McRealId::parse(&post_id)?;
    let thread = parse_optional_id(thread_id)?;
    let text = McRealCommentText::parse(&text)?;
    let ctx = account_ctx(None).await?;
    let account = ctx.account()?;
    let comment = McRealApi::add_comment(
        &ctx.token,
        &account,
        ctx.is_experimental,
        &post,
        &text,
        thread.as_ref(),
    )
    .await?;
    Ok(with_author_names(&ctx, account, vec![comment])
        .await?
        .remove(0))
}

#[tauri::command(rename_all = "camelCase")]
pub async fn mcreal_delete_comment(comment_id: String) -> Result<(), CommandError> {
    let comment = McRealId::parse(&comment_id)?;
    let ctx = account_ctx(None).await?;
    Ok(
        McRealApi::delete_comment(&ctx.token, &ctx.account()?, ctx.is_experimental, &comment)
            .await?,
    )
}

#[tauri::command(rename_all = "camelCase")]
pub async fn mcreal_vote_comment(
    comment_id: String,
    vote: Option<bool>,
) -> Result<(), CommandError> {
    let comment = McRealId::parse(&comment_id)?;
    let ctx = account_ctx(None).await?;
    Ok(McRealApi::vote_comment(
        &ctx.token,
        &ctx.account()?,
        ctx.is_experimental,
        &comment,
        vote,
    )
    .await?)
}

#[tauri::command(rename_all = "camelCase")]
pub async fn mcreal_report(
    accused: Uuid,
    post_id: String,
    comment_id: Option<String>,
    reasons: Vec<McRealReportReason>,
    note: String,
) -> Result<(), CommandError> {
    let report = McRealReport::new(
        accused,
        McRealId::parse(&post_id)?,
        parse_optional_id(comment_id)?,
        &reasons,
        &note,
    )?;
    let ctx = account_ctx(None).await?;
    Ok(McRealApi::report(&ctx.token, &ctx.account()?, ctx.is_experimental, &report).await?)
}

#[tauri::command(rename_all = "camelCase")]
pub async fn mcreal_get_profile(player_id: String) -> Result<McRealProfile, CommandError> {
    let ctx = account_ctx(None).await?;
    let account = ctx.account()?;
    let player = MinecraftApiService::new().resolve_uuid(&player_id).await?;
    let mut profile = McRealApi::profile(&ctx.token, &account, ctx.is_experimental, &player).await?;
    name_authors(&ctx, account, profile.posts_mut()).await?;
    Ok(profile)
}
