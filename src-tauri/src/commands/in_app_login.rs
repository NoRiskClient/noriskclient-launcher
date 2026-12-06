use crate::error::{AppError, CommandError};
use crate::minecraft::auth::minecraft_auth::MinecraftLoginFlow;
use crate::state::state_manager::State;
use crate::utils::referral_utils;
use log::{error, info, warn};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager, Runtime, Url};

const MICROSOFT_LOGIN_REDIRECT: &str = "https://login.live.com/oauth20_desktop.srf";
const MAIN_WINDOW: &str = "main";
const REDIRECT_POLL_INTERVAL: Duration = Duration::from_millis(200);
const SIGN_IN_TIMEOUT: Duration = Duration::from_secs(600);

struct PendingLogin {
    flow: MinecraftLoginFlow,
    return_to: Url,
}

static PENDING_LOGIN: Mutex<Option<PendingLogin>> = Mutex::new(None);

fn take_pending_login() -> Option<PendingLogin> {
    PENDING_LOGIN.lock().unwrap_or_else(|e| e.into_inner()).take()
}

fn has_pending_login() -> bool {
    PENDING_LOGIN.lock().unwrap_or_else(|e| e.into_inner()).is_some()
}

fn is_microsoft_redirect(url: &Url) -> bool {
    url.as_str().starts_with(MICROSOFT_LOGIN_REDIRECT)
}

pub async fn begin<R: Runtime>(app: AppHandle<R>) -> Result<(), CommandError> {
    let flow = State::get()
        .await?
        .minecraft_account_manager_v2
        .login_begin(None)
        .await?;

    let window = app
        .get_webview_window(MAIN_WINDOW)
        .ok_or_else(|| AppError::Other("Main window not found".to_string()))?;
    let return_to = match take_pending_login() {
        Some(previous) => previous.return_to,
        None => window.url().map_err(|e| AppError::Other(e.to_string()))?,
    };
    let sign_in_page: Url = flow
        .redirect_uri
        .parse()
        .map_err(|_| AppError::AccountError("Error parsing auth redirect URL".to_string()))?;

    *PENDING_LOGIN.lock().unwrap_or_else(|e| e.into_inner()) = Some(PendingLogin { flow, return_to });
    info!("[Login] Opening Microsoft sign-in inside the main web view");
    window
        .navigate(sign_in_page)
        .map_err(|e| AppError::Other(e.to_string()))?;

    tauri::async_runtime::spawn(watch_for_microsoft_redirect(app));
    Ok(())
}

pub fn intercept_microsoft_redirect<R: Runtime>(app: AppHandle<R>) -> impl Fn(&Url) -> bool + Send + 'static {
    move |url| {
        if !is_microsoft_redirect(url) {
            return true;
        }
        complete_from_redirect(app.clone(), url);
        false
    }
}

async fn watch_for_microsoft_redirect<R: Runtime>(app: AppHandle<R>) {
    let started = Instant::now();
    while has_pending_login() {
        if started.elapsed() > SIGN_IN_TIMEOUT {
            warn!("[Login] In-app sign-in timed out");
            if let Some(pending) = take_pending_login() {
                return_to_launcher(&app, pending.return_to);
            }
            return;
        }
        if let Some(url) = app.get_webview_window(MAIN_WINDOW).and_then(|w| w.url().ok()) {
            if is_microsoft_redirect(&url) {
                complete_from_redirect(app.clone(), &url);
                return;
            }
        }
        tokio::time::sleep(REDIRECT_POLL_INTERVAL).await;
    }
}

fn complete_from_redirect<R: Runtime>(app: AppHandle<R>, url: &Url) {
    let Some(pending) = take_pending_login() else {
        return;
    };
    let code = url
        .query_pairs()
        .find(|(key, _)| key == "code")
        .map(|(_, value)| value.into_owned());
    tauri::async_runtime::spawn(async move { finish(app, code, pending).await });
}

async fn finish<R: Runtime>(app: AppHandle<R>, code: Option<String>, pending: PendingLogin) {
    match code {
        Some(code) => match sign_in(&code, pending.flow).await {
            Ok(account_id) => {
                if let Err(e) = referral_utils::report_referral_after_login(account_id).await {
                    warn!("[Login] Failed to report referral: {}", e);
                }
            }
            Err(e) => error!("[Login] Finishing the in-app sign-in failed: {}", e),
        },
        None => info!("[Login] Sign-in was cancelled on the Microsoft page"),
    }
    return_to_launcher(&app, pending.return_to);
}

fn return_to_launcher<R: Runtime>(app: &AppHandle<R>, return_to: Url) {
    if let Some(window) = app.get_webview_window(MAIN_WINDOW) {
        if let Err(e) = window.navigate(return_to) {
            error!("[Login] Could not return to the launcher page: {}", e);
        }
    }
}

async fn sign_in(code: &str, flow: MinecraftLoginFlow) -> crate::error::Result<uuid::Uuid> {
    let account = State::get()
        .await?
        .minecraft_account_manager_v2
        .login_finish(code, flow)
        .await?;
    Ok(account.id)
}
