use crate::ads::policy::{self, AdSize, ConsentAction, ConsentMode, SlotId};
use crate::ads::{self, AdRect};
use crate::error::{AppError, CommandError};
use std::collections::BTreeMap;
use tauri::AppHandle;

#[tauri::command]
pub async fn ads_refresh(app: AppHandle, plus_sees_ads: bool) -> Result<BTreeMap<String, AdSize>, CommandError> {
    Ok(ads::configure(&app, plus_sees_ads).await)
}

fn hosted_slot(window: &tauri::Window, slot: String) -> Option<SlotId> {
    let label = window.label();
    if !policy::hosts_slot(label, &slot) {
        log::warn!("[Ads] Ignored slot {} reported by window {}", slot, label);
        return None;
    }
    Some(SlotId { slot, window: label.to_string() })
}

#[tauri::command]
pub async fn ads_set_bounds(
    app: AppHandle,
    window: tauri::Window,
    slot: String,
    rect: AdRect,
) -> Result<(), CommandError> {
    if let Some(slot) = hosted_slot(&window, slot) {
        ads::set_slot(&app, slot, rect).await;
    }
    Ok(())
}

#[tauri::command]
pub async fn ads_cover(app: AppHandle, window: tauri::Window, slot: String) -> Result<(), CommandError> {
    if let Some(slot) = hosted_slot(&window, slot) {
        ads::cover_slot(&app, &slot).await;
    }
    Ok(())
}

#[tauri::command]
pub async fn ads_hide(app: AppHandle, window: tauri::Window, slot: String) -> Result<(), CommandError> {
    if let Some(slot) = hosted_slot(&window, slot) {
        ads::clear_slot(&app, &slot).await;
    }
    Ok(())
}

#[tauri::command]
pub async fn ads_show_consent(app: AppHandle) -> Result<(), CommandError> {
    ads::show_consent(&app).await;
    Ok(())
}

#[tauri::command]
pub async fn ads_consent_action(app: AppHandle, action: String) -> Result<(), CommandError> {
    let action = ConsentAction::parse(&action)
        .ok_or_else(|| CommandError::from(AppError::Other("Unknown privacy answer".to_string())))?;
    ads::consent_action(&app, action);
    Ok(())
}

#[tauri::command]
pub fn ads_status() -> ads::AdsStatus {
    ads::status()
}

#[tauri::command]
pub fn ad_privacy(app: AppHandle, purposes: Vec<u32>) {
    ads::record_privacy(&app, &purposes);
}

#[tauri::command]
pub async fn ad_clicked(app: AppHandle) {
    log::debug!("[Ads] Ad click");
    ads::record_click(&app);
}

#[tauri::command]
pub fn ad_consent_mode(app: AppHandle, mode: String) {
    if let Some(mode) = ConsentMode::parse(&mode) {
        ads::page_consent_mode(&app, mode);
    }
}

#[tauri::command]
pub async fn open_ad_link(app: AppHandle, url: String) {
    ads::open_ad_link(&app, &url);
}

#[tauri::command]
pub fn ads_forget_consent(app: AppHandle) {
    ads::forget_consent(&app);
}
