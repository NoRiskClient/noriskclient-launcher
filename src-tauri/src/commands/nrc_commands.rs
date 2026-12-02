use crate::error::{AppError, CommandError};
#[cfg(desktop)]
use crate::minecraft::api::norisk_api::CrashlogDto;
use crate::minecraft::api::norisk_api::{AdventCalendarDay, LauncherTheme, NoRiskApi, ReferralInfo, UniquePlayersResponse, UserNotification};
use crate::minecraft::api::launcher_news_api::{LauncherNewsApi, LauncherNewsPage};
use crate::state::state_manager::State;
use chrono::{Duration as ChronoDuration, Utc};
use log::info;
use log::{debug, error};
use tauri::{AppHandle, Manager, Url, UserAttentionType, WebviewUrl, WebviewWindowBuilder};
#[cfg(desktop)]
use crate::utils::updater_utils;

#[tauri::command]
pub async fn get_launcher_news_command(page: u32, limit: u32) -> Result<LauncherNewsPage, CommandError> {
    debug!("Executing get_launcher_news_command (page {page}, limit {limit})");
    let state = State::get().await?;
    let is_experimental = state.config_manager.is_experimental_mode().await;
    Ok(LauncherNewsApi::get_page_cached(&state.content_cache, is_experimental, page, limit).await?)
}

#[cfg(desktop)]
#[tauri::command]
pub async fn discord_auth_link(app: AppHandle) -> Result<(), CommandError> {
    debug!("Executing discord_auth_link command");
    let state = State::get().await?;

    let is_experimental = state.config_manager.is_experimental_mode().await;

    let selected_account_arc = state
        .minecraft_account_manager_v2
        .get_active_account()
        .await?
        .ok_or(AppError::AccountError(
            "No active account found for Discord link.".to_string(),
        ))?;

    let norisk_creds = &selected_account_arc.norisk_credentials;
    let token = norisk_creds.get_token_for_mode(is_experimental)?;

    let url_string = format!(
        "https://api{}.norisk.gg/api/v1/core/oauth/discord?token={}",
        if is_experimental { "-staging" } else { "" },
        token
    );
    debug!("Generated Discord auth URL string: {}", url_string);

    let external_url = Url::parse(&url_string).map_err(|e| {
        CommandError::from(AppError::Other(format!(
            "Invalid URL format for Discord auth: {}",
            e
        )))
    })?;

    if let Some(window) = app.get_webview_window(crate::ipc_guard::DISCORD_SIGN_IN_LABEL) {
        debug!("Closing existing discord-signin window.");
        if let Err(e) = window.close().map_err(|e_close| {
            CommandError::from(AppError::Other(format!(
                "Failed to close existing Discord window: {}",
                e_close
            )))
        }) {
            debug!("Error closing existing discord-signin window: {:?}", e);
        }
    }

    let start_time = Utc::now();

    let window =
        WebviewWindowBuilder::new(&app, crate::ipc_guard::DISCORD_SIGN_IN_LABEL, WebviewUrl::External(external_url))
            .title("Discord X NoRiskClient")
            .always_on_top(true)
            .center()
            .inner_size(500.0, 700.0)
            .min_inner_size(400.0, 500.0)
            .max_inner_size(1250.0, 1000.0)
            .build()
            .map_err(|e| {
                CommandError::from(AppError::Other(format!(
                    "Failed to build Discord window: {}",
                    e
                )))
            })?;

    window
        .request_user_attention(Some(UserAttentionType::Critical))
        .map_err(|e| {
            CommandError::from(AppError::Other(format!(
                "Failed to request user attention for Discord window: {}",
                e
            )))
        })?;
    debug!("Discord sign-in window opened.");

    while (Utc::now() - start_time) < ChronoDuration::minutes(10) {
        match window.url().map_err(|e| {
            CommandError::from(AppError::Other(format!(
                "Failed to get Discord window URL: {}",
                e
            )))
        }) {
            Ok(current_url) => {
                let current_url_str = current_url.as_str();
                if current_url_str
                    .starts_with("https://api.norisk.gg/api/v1/core/oauth/discord/complete")
                    || current_url_str.starts_with(
                        "https://api-staging.norisk.gg/api/v1/core/oauth/discord/complete",
                    )
                {
                    debug!("Discord authentication successful, closing window.");
                    tokio::time::sleep(std::time::Duration::from_millis(1000)).await;
                    window.close().map_err(|e_close| {
                        CommandError::from(AppError::Other(format!(
                            "Failed to close Discord window after auth: {}",
                            e_close
                        )))
                    })?;
                    return Ok(());
                }
            }
            Err(e) => {
                debug!(
                    "Error getting window URL (assuming closed by user): {:?}",
                    e
                );
                return Ok(());
            }
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    debug!("Discord auth timed out after 10 minutes.");
    window.close().map_err(|e_close| {
        CommandError::from(AppError::Other(format!(
            "Failed to close Discord window after timeout: {}",
            e_close
        )))
    })?;
    Ok(())
}

#[tauri::command]
pub async fn discord_auth_status() -> Result<bool, CommandError> {
    debug!("Executing discord_auth_status command");
    let state = State::get().await?;
    let is_experimental = state.config_manager.is_experimental_mode().await;

    let selected_account_arc = state
        .minecraft_account_manager_v2
        .get_active_account()
        .await?
        .ok_or(AppError::AccountError(
            "No active account found for Discord status check.".to_string(),
        ))?;

    let account_id_str = selected_account_arc.id.to_string();
    let norisk_creds = &selected_account_arc.norisk_credentials;
    let token = norisk_creds.get_token_for_mode(is_experimental)?;

    debug!(
        "Checking Discord link status for account {} (experimental: {})",
        account_id_str, is_experimental
    );

    Ok(NoRiskApi::discord_link_status(&token, &account_id_str, is_experimental).await?)
}

#[tauri::command]
pub async fn discord_auth_unlink() -> Result<(), CommandError> {
    debug!("Executing discord_auth_unlink command");
    let state = State::get().await?;
    let is_experimental = state.config_manager.is_experimental_mode().await;

    let selected_account_arc = state
        .minecraft_account_manager_v2
        .get_active_account()
        .await?
        .ok_or(AppError::AccountError(
            "No active account found for Discord unlink.".to_string(),
        ))?;

    let account_id_str = selected_account_arc.id.to_string();
    let norisk_creds = &selected_account_arc.norisk_credentials;
    let token = norisk_creds.get_token_for_mode(is_experimental)?;

    debug!(
        "Unlinking Discord for account {} (experimental: {})",
        account_id_str, is_experimental
    );

    NoRiskApi::unlink_discord(&token, &account_id_str, is_experimental).await?;
    Ok(())
}

#[cfg(desktop)]
#[tauri::command]
pub async fn github_auth_link(app: AppHandle) -> Result<(), CommandError> {
    debug!("Executing github_auth_link command");
    let state = State::get().await?;

    let is_experimental = state.config_manager.is_experimental_mode().await;

    let selected_account_arc = state
        .minecraft_account_manager_v2
        .get_active_account()
        .await?
        .ok_or(AppError::AccountError(
            "No active account found for GitHub link.".to_string(),
        ))?;

    let norisk_creds = &selected_account_arc.norisk_credentials;
    let token = norisk_creds.get_token_for_mode(is_experimental)?;

    let url_string = format!(
        "https://api{}.norisk.gg/api/v1/core/oauth/github?token={}",
        if is_experimental { "-staging" } else { "" },
        token
    );
    debug!("Generated GitHub auth URL string: {}", url_string);

    let external_url = Url::parse(&url_string).map_err(|e| {
        CommandError::from(AppError::Other(format!(
            "Invalid URL format for GitHub auth: {}",
            e
        )))
    })?;

    if let Some(window) = app.get_webview_window(crate::ipc_guard::GITHUB_SIGN_IN_LABEL) {
        debug!("Closing existing github-signin window.");
        if let Err(e) = window.close().map_err(|e_close| {
            CommandError::from(AppError::Other(format!(
                "Failed to close existing GitHub window: {}",
                e_close
            )))
        }) {
            debug!("Error closing existing github-signin window: {:?}", e);
        }
    }

    let start_time = Utc::now();

    let window =
        WebviewWindowBuilder::new(&app, crate::ipc_guard::GITHUB_SIGN_IN_LABEL, WebviewUrl::External(external_url))
            .title("GitHub X NoRiskClient")
            .always_on_top(true)
            .center()
            .inner_size(500.0, 700.0)
            .min_inner_size(400.0, 500.0)
            .max_inner_size(1250.0, 1000.0)
            .build()
            .map_err(|e| {
                CommandError::from(AppError::Other(format!(
                    "Failed to build GitHub window: {}",
                    e
                )))
            })?;

    window
        .request_user_attention(Some(UserAttentionType::Critical))
        .map_err(|e| {
            CommandError::from(AppError::Other(format!(
                "Failed to request user attention for GitHub window: {}",
                e
            )))
        })?;
    debug!("GitHub sign-in window opened.");

    while (Utc::now() - start_time) < ChronoDuration::minutes(10) {
        match window.url().map_err(|e| {
            CommandError::from(AppError::Other(format!(
                "Failed to get GitHub window URL: {}",
                e
            )))
        }) {
            Ok(current_url) => {
                let current_url_str = current_url.as_str();
                if current_url_str
                    .starts_with("https://api.norisk.gg/api/v1/core/oauth/github/complete")
                    || current_url_str.starts_with(
                        "https://api-staging.norisk.gg/api/v1/core/oauth/github/complete",
                    )
                {
                    debug!("GitHub authentication successful, closing window.");
                    tokio::time::sleep(std::time::Duration::from_millis(1000)).await;
                    window.close().map_err(|e_close| {
                        CommandError::from(AppError::Other(format!(
                            "Failed to close GitHub window after auth: {}",
                            e_close
                        )))
                    })?;
                    return Ok(());
                }
            }
            Err(e) => {
                debug!(
                    "Error getting window URL (assuming closed by user): {:?}",
                    e
                );
                return Ok(());
            }
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    debug!("GitHub auth timed out after 10 minutes.");
    window.close().map_err(|e_close| {
        CommandError::from(AppError::Other(format!(
            "Failed to close GitHub window after timeout: {}",
            e_close
        )))
    })?;
    Ok(())
}

#[tauri::command]
pub async fn github_auth_status() -> Result<bool, CommandError> {
    debug!("Executing github_auth_status command");
    let state = State::get().await?;
    let is_experimental = state.config_manager.is_experimental_mode().await;

    let selected_account_arc = state
        .minecraft_account_manager_v2
        .get_active_account()
        .await?
        .ok_or(AppError::AccountError(
            "No active account found for GitHub status check.".to_string(),
        ))?;

    let account_id_str = selected_account_arc.id.to_string();
    let norisk_creds = &selected_account_arc.norisk_credentials;
    let token = norisk_creds.get_token_for_mode(is_experimental)?;

    debug!(
        "Checking GitHub link status for account {} (experimental: {})",
        account_id_str, is_experimental
    );

    Ok(NoRiskApi::github_link_status(&token, &account_id_str, is_experimental).await?)
}

#[tauri::command]
pub async fn github_auth_unlink() -> Result<(), CommandError> {
    debug!("Executing github_auth_unlink command");
    let state = State::get().await?;
    let is_experimental = state.config_manager.is_experimental_mode().await;

    let selected_account_arc = state
        .minecraft_account_manager_v2
        .get_active_account()
        .await?
        .ok_or(AppError::AccountError(
            "No active account found for GitHub unlink.".to_string(),
        ))?;

    let account_id_str = selected_account_arc.id.to_string();
    let norisk_creds = &selected_account_arc.norisk_credentials;
    let token = norisk_creds.get_token_for_mode(is_experimental)?;

    debug!(
        "Unlinking GitHub for account {} (experimental: {})",
        account_id_str, is_experimental
    );

    NoRiskApi::unlink_github(&token, &account_id_str, is_experimental).await?;
    Ok(())
}

#[cfg(desktop)]
#[tauri::command]
pub async fn check_crash_log_command(
    payload: CrashlogDto,
) -> Result<serde_json::Value, CommandError> {
    debug!(
        "Executing check_crash_log_command with payload: {:?}",
        payload
    );
    let state = State::get().await?;
    let is_experimental = state.config_manager.is_experimental_mode().await;

    let selected_account_arc = state
        .minecraft_account_manager_v2
        .get_active_account()
        .await?
        .ok_or(AppError::AccountError(
            "No active account found for checking crash log.".to_string(),
        ))?;

    let norisk_creds = &selected_account_arc.norisk_credentials;
    let token = norisk_creds.get_token_for_mode(is_experimental)?;

    let result = NoRiskApi::check_crash_log(
        &token,
        &payload,
        &selected_account_arc.id.to_string(),
        is_experimental,
    )
    .await?;
    Ok(result)
}

#[tauri::command]
pub async fn log_message_command(level: String, message: String) -> Result<(), CommandError> {
    match level.to_lowercase().as_str() {
        "debug" => debug!("[Frontend] {}", message),
        "info" => info!("[Frontend] {}", message),
        "warn" => log::warn!("[Frontend] {}", message),
        "error" => error!("[Frontend] {}", message),
        _ => info!("[Frontend] {}", message),
    }
    Ok(())
}

#[tauri::command]
pub async fn get_mobile_app_token() -> Result<String, CommandError> {
    debug!("Executing get_mobile_app_token command");
    let state = State::get().await?;
    let is_experimental = state.config_manager.is_experimental_mode().await;

    let selected_account_arc = state
        .minecraft_account_manager_v2
        .get_active_account()
        .await?
        .ok_or(AppError::AccountError(
            "No active account found for mobile app token.".to_string(),
        ))?;

    let account_id_str = selected_account_arc.id.to_string();
    let norisk_creds = &selected_account_arc.norisk_credentials;
    let token = norisk_creds.get_token_for_mode(is_experimental)?;

    debug!(
        "Getting mobile app token for account {} (experimental: {})",
        account_id_str, is_experimental
    );

    Ok(NoRiskApi::get_mcreal_app_token(&token, &account_id_str, is_experimental).await?)
}

#[tauri::command]
pub async fn reset_mobile_app_token() -> Result<String, CommandError> {
    debug!("Executing reset_mobile_app_token command");
    let state = State::get().await?;
    let is_experimental = state.config_manager.is_experimental_mode().await;

    let selected_account_arc = state
        .minecraft_account_manager_v2
        .get_active_account()
        .await?
        .ok_or(AppError::AccountError(
            "No active account found for mobile app token reset.".to_string(),
        ))?;

    let account_id_str = selected_account_arc.id.to_string();
    let norisk_creds = &selected_account_arc.norisk_credentials;
    let token = norisk_creds.get_token_for_mode(is_experimental)?;

    debug!(
        "Resetting mobile app token for account {} (experimental: {})",
        account_id_str, is_experimental
    );

    Ok(NoRiskApi::reset_mcreal_app_token(&token, &account_id_str, is_experimental).await?)
}

#[cfg(desktop)]
#[tauri::command]
pub async fn check_update_available_command(app: AppHandle) -> Result<Option<crate::utils::updater_utils::UpdateInfo>, CommandError> {
    debug!("Executing check_update_available_command");

    let state = State::get().await?;
    let config = state.config_manager.get_config().await;
    let is_beta_channel = config.check_beta_channel;

    debug!("Using beta channel setting from config: {}", is_beta_channel);
    Ok(updater_utils::check_update_available(&app, is_beta_channel).await?)
}

#[cfg(desktop)]
#[tauri::command]
pub fn get_launcher_update_command() -> Option<crate::utils::background_updater::LauncherUpdate> {
    crate::utils::background_updater::ready_update()
}

#[cfg(desktop)]
#[tauri::command]
pub async fn download_and_install_update_command(app: AppHandle) -> Result<(), CommandError> {
    debug!("Executing download_and_install_update_command");

    let state = State::get().await?;
    let config = state.config_manager.get_config().await;
    let is_beta_channel = config.check_beta_channel;

    debug!("Using beta channel setting from config: {}", is_beta_channel);
    updater_utils::download_and_install_update(&app, is_beta_channel).await?;
    Ok(())
}

#[tauri::command]
pub async fn get_advent_calendar_command() -> Result<Vec<AdventCalendarDay>, CommandError> {
    debug!("Executing get_advent_calendar_command");
    let state = State::get().await?;
    let is_experimental = state.config_manager.is_experimental_mode().await;

    let selected_account_arc = state
        .minecraft_account_manager_v2
        .get_active_account()
        .await?
        .ok_or(AppError::AccountError(
            "No active account found for advent calendar.".to_string(),
        ))?;

    let account_id_str = selected_account_arc.id.to_string();
    let norisk_creds = &selected_account_arc.norisk_credentials;
    let token = norisk_creds.get_token_for_mode(is_experimental)?;

    debug!(
        "Fetching advent calendar for account {} (experimental: {})",
        account_id_str, is_experimental
    );

    Ok(NoRiskApi::get_advent_calendar(&token, &account_id_str, is_experimental).await?)
}

#[tauri::command]
pub async fn claim_advent_calendar_day_command(tag: u32) -> Result<AdventCalendarDay, CommandError> {
    debug!("Executing claim_advent_calendar_day_command with tag: {}", tag);
    let state = State::get().await?;
    let is_experimental = state.config_manager.is_experimental_mode().await;

    let selected_account_arc = state
        .minecraft_account_manager_v2
        .get_active_account()
        .await?
        .ok_or(AppError::AccountError(
            "No active account found for claiming advent calendar day.".to_string(),
        ))?;

    let account_id_str = selected_account_arc.id.to_string();
    let norisk_creds = &selected_account_arc.norisk_credentials;
    let token = norisk_creds.get_token_for_mode(is_experimental)?;

    debug!(
        "Claiming advent calendar day {} for account {} (experimental: {})",
        tag, account_id_str, is_experimental
    );

    Ok(NoRiskApi::claim_advent_calendar_day(&token, tag, &account_id_str, is_experimental).await?)
}

/// The launcher themes the active account owns. No account, no themes.
#[tauri::command]
pub async fn get_owned_themes_command() -> Result<Vec<LauncherTheme>, CommandError> {
    let state = State::get().await?;
    let is_experimental = state.config_manager.is_experimental_mode().await;

    let Some(account) = state.minecraft_account_manager_v2.get_active_account().await? else {
        return Ok(Vec::new());
    };
    let token = account.norisk_credentials.get_token_for_mode(is_experimental)?;

    Ok(NoRiskApi::get_owned_themes(&token, is_experimental).await?)
}

/// Get information about a referral code.
/// This is a public endpoint that doesn't require authentication.
/// Used to display referrer info in the UI before login.
#[tauri::command]
pub async fn get_referral_info(code: String) -> Result<ReferralInfo, CommandError> {
    debug!("Executing get_referral_info command for code: {}", code);

    let state = State::get().await?;
    let is_experimental = state.config_manager.is_experimental_mode().await;

    Ok(NoRiskApi::get_referral_info(&code, is_experimental).await?)
}

/// Get all notifications for the current user
#[tauri::command]
pub async fn get_notifications() -> Result<Vec<UserNotification>, CommandError> {
    debug!("Executing get_notifications command");
    let state = State::get().await?;
    let is_experimental = state.config_manager.is_experimental_mode().await;

    let selected_account_arc = state
        .minecraft_account_manager_v2
        .get_active_account()
        .await?
        .ok_or(AppError::AccountError(
            "No active account found for notifications.".to_string(),
        ))?;

    let account_id_str = selected_account_arc.id.to_string();
    let norisk_creds = &selected_account_arc.norisk_credentials;
    let token = norisk_creds.get_token_for_mode(is_experimental)?;

    debug!(
        "Fetching notifications for account {} (experimental: {})",
        account_id_str, is_experimental
    );

    Ok(NoRiskApi::get_notifications(&token, &account_id_str, is_experimental).await?)
}

/// Mark all notifications as read
#[tauri::command]
pub async fn mark_all_notifications_read() -> Result<(), CommandError> {
    debug!("Executing mark_all_notifications_read command");
    let state = State::get().await?;
    let is_experimental = state.config_manager.is_experimental_mode().await;

    let selected_account_arc = state
        .minecraft_account_manager_v2
        .get_active_account()
        .await?
        .ok_or(AppError::AccountError(
            "No active account found for marking notifications read.".to_string(),
        ))?;

    let account_id_str = selected_account_arc.id.to_string();
    let norisk_creds = &selected_account_arc.norisk_credentials;
    let token = norisk_creds.get_token_for_mode(is_experimental)?;

    debug!(
        "Marking all notifications as read for account {} (experimental: {})",
        account_id_str, is_experimental
    );

    NoRiskApi::mark_all_notifications_read(&token, &account_id_str, is_experimental).await?;
    Ok(())
}

#[tauri::command]
pub async fn mark_notification_read(notification_id: String) -> Result<(), CommandError> {
    debug!("Executing mark_notification_read command");
    let state = State::get().await?;
    let is_experimental = state.config_manager.is_experimental_mode().await;

    let selected_account_arc = state
        .minecraft_account_manager_v2
        .get_active_account()
        .await?
        .ok_or(AppError::AccountError(
            "No active account found for marking notification read.".to_string(),
        ))?;

    let account_id_str = selected_account_arc.id.to_string();
    let norisk_creds = &selected_account_arc.norisk_credentials;
    let token = norisk_creds.get_token_for_mode(is_experimental)?;

    debug!(
        "Marking notification as read for account {} (experimental: {})",
        account_id_str, is_experimental
    );

    NoRiskApi::mark_notification_read(&token, &notification_id, &account_id_str, is_experimental).await?;
    Ok(())
}

#[tauri::command]
pub async fn get_unique_players_24h_command() -> Result<UniquePlayersResponse, CommandError> {
    debug!("Executing get_unique_players_24h_command");
    let state = State::get().await?;
    let is_experimental = state.config_manager.is_experimental_mode().await;
    Ok(NoRiskApi::get_unique_players_24h(is_experimental).await?)
}