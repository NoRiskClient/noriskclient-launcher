use crate::error::{AppError, CommandError};
use crate::state::ads_choice_store::{self, AdsChoiceRecord};
use crate::state::state_manager::State;
use sqlx::SqlitePool;
use tauri::{command, AppHandle, Emitter};

pub const ADS_CHOICE_CHANGED_EVENT: &str = "ads-choice-changed";

async fn pool() -> Result<SqlitePool, CommandError> {
    let state = State::get().await?;
    crate::state::db::pool_of(&state.db)
        .await
        .ok_or_else(|| AppError::Other("The launcher database is not available".to_string()).into())
}

#[command]
pub async fn get_ads_choice() -> Result<Option<AdsChoiceRecord>, CommandError> {
    Ok(ads_choice_store::load(&pool().await?).await?)
}

#[command]
pub async fn set_ads_choice(app: AppHandle, record: AdsChoiceRecord) -> Result<AdsChoiceRecord, CommandError> {
    ads_choice_store::save(&pool().await?, &record).await?;
    if let Err(e) = app.emit(ADS_CHOICE_CHANGED_EVENT, record) {
        log::warn!("[Ads] Could not announce the new ads choice: {e}");
    }
    Ok(record)
}

#[command]
pub async fn reset_ads_choice() -> Result<(), CommandError> {
    Ok(ads_choice_store::clear(&pool().await?).await?)
}
