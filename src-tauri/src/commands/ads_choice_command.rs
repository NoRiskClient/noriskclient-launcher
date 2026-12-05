use crate::error::CommandError;
use crate::state::ads_choice_store::{self, AdsChoiceRecord};
use crate::state::db::launcher_pool;
use tauri::{command, AppHandle, Emitter};

pub const ADS_CHOICE_CHANGED_EVENT: &str = "ads-choice-changed";

#[command]
pub async fn get_ads_choice() -> Result<Option<AdsChoiceRecord>, CommandError> {
    Ok(ads_choice_store::load(&launcher_pool().await?).await?)
}

#[command]
pub async fn set_ads_choice(app: AppHandle, record: AdsChoiceRecord) -> Result<AdsChoiceRecord, CommandError> {
    ads_choice_store::save(&launcher_pool().await?, &record).await?;
    if let Err(e) = app.emit(ADS_CHOICE_CHANGED_EVENT, record) {
        log::warn!("[Ads] Could not announce the new ads choice: {e}");
    }
    Ok(record)
}

#[command]
pub async fn reset_ads_choice() -> Result<(), CommandError> {
    Ok(ads_choice_store::clear(&launcher_pool().await?).await?)
}

#[command]
pub async fn launcher_used_since() -> Result<Option<i64>, CommandError> {
    #[cfg(desktop)]
    {
        let oldest = crate::state::profile_store::oldest_profile_created(&launcher_pool().await?).await?;
        Ok(oldest.map(|created| created.timestamp_millis()))
    }
    #[cfg(not(desktop))]
    Ok(None)
}
