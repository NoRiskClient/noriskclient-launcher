use crate::error::{AppError, CommandError};
use crate::friends::api::FriendsApi;
use crate::friends::chat::{ChatAuth, ChatBackend, ChatCapabilities, ChatMessage, ChatSummary, ImageUpload, MessagePage, OutgoingMessage, SyncedMessages};
use crate::friends::models::{FriendRequestWithUsers, FriendsFriendUser, FriendsUser, OnlineState, StoredFriends};
use crate::state::db::launcher_pool;
use crate::state::offline_snapshot::{OfflineSnapshot, Part};
use crate::state::State;
use log::warn;
use serde::Serialize;
use uuid::Uuid;

const PAGE: u32 = 25;

async fn get_auth_info() -> Result<(String, Uuid, String, bool), CommandError> {
    let state = State::get().await.map_err(|e| CommandError::from(e))?;

    let account = state
        .minecraft_account_manager_v2
        .get_active_account()
        .await
        .map_err(|e| CommandError::from(e))?
        .ok_or_else(|| CommandError::from(AppError::NoCredentialsError))?;

    let is_experimental = state.config_manager.get_config().await.is_experimental;

    let norisk_token = account.norisk_credentials.current_token(is_experimental)
        .ok_or_else(|| CommandError { message: "No NoRisk token available".to_string(), kind: "NoToken".to_string(), ..Default::default() })?;

    Ok((
        norisk_token.value.clone(),
        account.id,
        account.username.clone(),
        is_experimental,
    ))
}

async fn offline_owner() -> Result<Option<(Uuid, bool)>, CommandError> {
    let state = State::get().await?;
    let is_experimental = state.config_manager.get_config().await.is_experimental;
    let accounts = state.minecraft_account_manager_v2.get_all_accounts().await?;
    Ok(accounts.into_iter().find(|account| account.active).map(|account| (account.id, is_experimental)))
}

async fn remember<T: Serialize + Sync>(account: Uuid, is_experimental: bool, part: Part, value: &T) {
    match launcher_pool().await {
        Ok(pool) => OfflineSnapshot { pool: &pool, account, is_experimental }.remember(part, value).await,
        Err(e) => warn!("[Friends] {:?} was not stored for offline use: {}", part, e),
    }
}

#[tauri::command]
pub async fn get_stored_friends() -> Result<Option<StoredFriends>, CommandError> {
    let Some((account, is_experimental)) = offline_owner().await? else {
        return Ok(None);
    };
    let pool = launcher_pool().await?;
    let stored = OfflineSnapshot { pool: &pool, account, is_experimental };
    Ok(Some(StoredFriends {
        account,
        user: stored.load(Part::User).await,
        friends: stored.load(Part::Friends).await.unwrap_or_default(),
        chats: stored.load(Part::Chats).await.unwrap_or_default(),
    }))
}

#[tauri::command]
pub async fn get_friends() -> Result<Vec<FriendsFriendUser>, CommandError> {
    let (token, uuid, _, is_experimental) = get_auth_info().await?;

    let (info, presence) = tokio::join!(
        FriendsApi::get_friends(&token, &uuid, is_experimental),
        FriendsApi::get_presence(&token, is_experimental),
    );
    let mut friends = info.map_err(CommandError::from)?.friends;
    presence
        .inspect_err(|e| warn!("[Friends] Presence of the friends is unknown: {}", e))
        .unwrap_or_default()
        .add_to(&mut friends);
    let offline: Vec<_> = friends.iter().map(FriendsFriendUser::as_offline).collect();
    remember(uuid, is_experimental, Part::Friends, &offline).await;

    Ok(friends)
}

#[tauri::command]
pub async fn get_pending_requests() -> Result<Vec<FriendRequestWithUsers>, CommandError> {
    let (token, uuid, _, is_experimental) = get_auth_info().await?;

    let info = FriendsApi::get_friends(&token, &uuid, is_experimental)
        .await
        .map_err(|e| CommandError::from(e))?;

    Ok(info.pending)
}

#[tauri::command]
pub async fn get_friends_user() -> Result<FriendsUser, CommandError> {
    let (token, uuid, username, is_experimental) = get_auth_info().await?;

    let launcher_is_live = State::get().await?.live.is_connected().await;
    let user = FriendsApi::get_current_user(&token, &username, is_experimental, launcher_is_live)
        .await
        .map_err(|e| CommandError::from(e))?;
    remember(uuid, is_experimental, Part::User, &user.as_offline()).await;

    Ok(user)
}

#[tauri::command(rename_all = "camelCase")]
pub async fn send_friend_request(target_name: String) -> Result<(), CommandError> {
    let (token, _, _, is_experimental) = get_auth_info().await?;

    FriendsApi::send_friend_request(&token, &target_name, is_experimental)
        .await
        .map_err(|e| CommandError::from(e))?;

    Ok(())
}

#[tauri::command(rename_all = "camelCase")]
pub async fn accept_friend_request(target_uuid: Uuid) -> Result<(), CommandError> {
    let (token, _, _, is_experimental) = get_auth_info().await?;

    FriendsApi::accept_friend_request(&token, target_uuid, is_experimental)
        .await
        .map_err(|e| CommandError::from(e))?;

    Ok(())
}

#[tauri::command(rename_all = "camelCase")]
pub async fn deny_friend_request(target_uuid: Uuid) -> Result<(), CommandError> {
    let (token, _, _, is_experimental) = get_auth_info().await?;

    FriendsApi::remove_friend(&token, target_uuid, is_experimental)
        .await
        .map_err(|e| CommandError::from(e))?;

    Ok(())
}

#[tauri::command(rename_all = "camelCase")]
pub async fn remove_friend(target_uuid: Uuid) -> Result<(), CommandError> {
    let (token, _, _, is_experimental) = get_auth_info().await?;

    FriendsApi::remove_friend(&token, target_uuid, is_experimental)
        .await
        .map_err(|e| CommandError::from(e))?;

    Ok(())
}

#[tauri::command]
pub async fn set_online_status(status: OnlineState) -> Result<OnlineState, CommandError> {
    let (token, _, _, is_experimental) = get_auth_info().await?;

    let new_status = FriendsApi::update_status(&token, status, is_experimental)
        .await
        .map_err(|e| CommandError::from(e))?;

    Ok(new_status)
}

#[tauri::command(rename_all = "camelCase")]
pub async fn toggle_friend_ping(friend_uuid: Uuid) -> Result<bool, CommandError> {
    let (token, _, _, is_experimental) = get_auth_info().await?;

    let enabled = FriendsApi::toggle_ping(&token, friend_uuid, is_experimental)
        .await
        .map_err(|e| CommandError::from(e))?;

    Ok(enabled)
}

#[tauri::command]
pub async fn update_privacy_setting(
    setting: String,
    value: bool,
) -> Result<(), CommandError> {
    let (token, _, _, is_experimental) = get_auth_info().await?;

    FriendsApi::update_privacy_setting(&token, &setting, value, is_experimental)
        .await
        .map_err(|e| CommandError::from(e))?;

    Ok(())
}

async fn chat_auth() -> Result<ChatAuth, CommandError> {
    let (token, account, _, is_experimental) = get_auth_info().await?;
    Ok(ChatAuth { token, account, is_experimental })
}

#[tauri::command]
pub fn chat_capabilities() -> ChatCapabilities {
    ChatBackend::current().capabilities()
}

#[tauri::command(rename_all = "camelCase")]
pub async fn get_or_create_chat(friend_uuid: Uuid) -> Result<ChatSummary, CommandError> {
    let auth = chat_auth().await?;
    Ok(ChatBackend::current().private_chat(&auth, &friend_uuid).await?)
}

#[tauri::command]
pub async fn get_private_chats() -> Result<Vec<ChatSummary>, CommandError> {
    let auth = chat_auth().await?;
    let chats = ChatBackend::current().chats(&auth).await?;
    remember(auth.account, auth.is_experimental, Part::Chats, &chats).await;
    Ok(chats)
}

#[tauri::command(rename_all = "camelCase")]
pub async fn get_chat_messages(chat_id: String, cursor: Option<String>, limit: Option<u32>) -> Result<MessagePage, CommandError> {
    let auth = chat_auth().await?;
    Ok(ChatBackend::current().messages(&auth, &chat_id, cursor.as_deref(), limit.unwrap_or(PAGE)).await?)
}

#[tauri::command(rename_all = "camelCase")]
pub async fn get_stored_messages(chat_id: String) -> Result<Option<MessagePage>, CommandError> {
    let Some((account, is_experimental)) = offline_owner().await? else {
        return Ok(None);
    };
    let auth = ChatAuth { token: String::new(), account, is_experimental };
    Ok(ChatBackend::current().stored(&auth, &chat_id).await?)
}

#[tauri::command(rename_all = "camelCase")]
pub async fn sync_chat_messages(chat_id: String) -> Result<SyncedMessages, CommandError> {
    let auth = chat_auth().await?;
    Ok(ChatBackend::current().sync(&auth, &chat_id, PAGE).await?)
}

#[tauri::command(rename_all = "camelCase")]
pub async fn send_chat_message(chat_id: String, message: OutgoingMessage) -> Result<ChatMessage, CommandError> {
    let auth = chat_auth().await?;
    Ok(ChatBackend::current().send(&auth, &chat_id, &message).await?)
}

#[tauri::command(rename_all = "camelCase")]
pub async fn send_chat_images(chat_id: String, message: OutgoingMessage, images: Vec<ImageUpload>) -> Result<ChatMessage, CommandError> {
    let auth = chat_auth().await?;
    Ok(ChatBackend::current().send_images(&auth, &chat_id, &message, &images).await?)
}

#[tauri::command(rename_all = "camelCase")]
pub async fn mark_chat_read(chat_id: String, message_id: Option<String>) -> Result<(), CommandError> {
    let auth = chat_auth().await?;
    Ok(ChatBackend::current().mark_read(&auth, &chat_id, message_id.as_deref()).await?)
}

#[tauri::command(rename_all = "camelCase")]
pub async fn edit_chat_message(message_id: String, content: String) -> Result<ChatMessage, CommandError> {
    let auth = chat_auth().await?;
    Ok(ChatBackend::current().edit(&auth, &message_id, &content).await?)
}

#[tauri::command(rename_all = "camelCase")]
pub async fn delete_chat_message(message_id: String) -> Result<(), CommandError> {
    let auth = chat_auth().await?;
    Ok(ChatBackend::current().delete(&auth, &message_id).await?)
}

#[tauri::command(rename_all = "camelCase")]
pub async fn add_message_reaction(message_id: String, emoji: String) -> Result<(), CommandError> {
    let auth = chat_auth().await?;
    Ok(ChatBackend::current().react(&auth, &message_id, &emoji, true).await?)
}

#[tauri::command(rename_all = "camelCase")]
pub async fn remove_message_reaction(message_id: String, emoji: String) -> Result<(), CommandError> {
    let auth = chat_auth().await?;
    Ok(ChatBackend::current().react(&auth, &message_id, &emoji, false).await?)
}

#[cfg(desktop)]
#[tauri::command]
pub async fn open_friends_window(app: tauri::AppHandle) -> Result<(), CommandError> {
    crate::utils::friends_window::open(&app).await.map_err(CommandError::from)
}

#[cfg(desktop)]
#[tauri::command(rename_all = "camelCase")]
pub async fn open_chat_window(app: tauri::AppHandle, friend_uuid: Uuid) -> Result<(), CommandError> {
    crate::utils::friends_window::open_chat(&app, friend_uuid).await.map_err(CommandError::from)
}
