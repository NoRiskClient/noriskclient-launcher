use crate::error::{AppError, Result};
use crate::utils::api_base;
use std::collections::HashMap;
use std::future::Future;
use std::path::PathBuf;

use base64::prelude::{BASE64_STANDARD, BASE64_URL_SAFE_NO_PAD};
use base64::Engine;

use chrono::{DateTime, Duration, Utc};
use jsonwebtoken::{decode, Algorithm, DecodingKey, Validation};
use log::debug;
use log::error;
use log::info;
use log::trace;
use log::warn;
#[cfg(desktop)]
use machineid_rs::{Encryption, HWIDComponent, IdBuilder};
use once_cell::sync::Lazy;
use p256::ecdsa::signature::Signer;
use p256::ecdsa::{Signature, SigningKey, VerifyingKey};
use p256::pkcs8::{DecodePrivateKey, EncodePrivateKey, LineEnding};
use rand::rngs::OsRng;
use rand::Rng;
use reqwest::header::HeaderMap;
use reqwest::{Response, StatusCode};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sha2::Digest;
use std::sync::Arc;
use tokio::fs;
use tokio::sync::{oneshot, Mutex, RwLock};
use uuid::Uuid;
use axum::{
    extract::Query,
    response::Html,
    routing::get,
    Router,
};
use tokio::net::TcpListener;

use crate::config::{ProjectDirsExt, HTTP_CLIENT, LAUNCHER_DIRECTORY};
use crate::minecraft::api::mc_api::MinecraftApiService;
use crate::minecraft::api::NoRiskApi;
use crate::minecraft::api::norisk_api::ReviewLogin;
use crate::minecraft::auth::twitch_auth::{self, RefreshOutcome, TwitchToken};
use crate::state::event_state::{EventPayload, EventType};
use crate::state::state_manager::State;
use crate::utils::file_utils::{read_file_content_lossy, write_atomic};

#[derive(Debug, Serialize, Deserialize)]
pub struct NoRiskTokenClaims {
    exp: usize,
    username: String,
}

/// Represents the authentication flow used to create an account
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
pub enum AuthFlow {
    /// SISU/Device flow (Xbox app style authentication)
    #[default]
    Sisu,
    /// Direct OAuth flow (browser-based login, AuthMe style)
    Direct,
    Review,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Credentials {
    pub id: Uuid,
    pub username: String,
    pub access_token: String,
    pub refresh_token: String,
    pub expires: DateTime<Utc>,
    pub norisk_credentials: NoRiskCredentials,
    pub active: bool,
    /// If true, the launcher will not show the child-protection multiplayer warning modal for this account
    #[serde(default)]
    pub ignore_child_protection_warning: bool,
    /// The authentication flow used to create this account (optional for backwards compatibility)
    #[serde(default)]
    pub auth_flow: Option<AuthFlow>,
    /// Absolute expiry of the *Minecraft* access_token (distinct from `expires`, the Microsoft OAuth
    /// token). `None` for accounts from older launcher versions → treated as stale to refresh once.
    #[serde(default)]
    pub mc_access_token_expires: Option<DateTime<Utc>>,
    #[serde(default)]
    pub twitch_token: Option<TwitchToken>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub review_code: Option<String>,
}

impl Credentials {
    pub fn is_review(&self) -> bool {
        self.auth_flow == Some(AuthFlow::Review)
    }

    pub fn needs_staging(&self) -> bool {
        self.is_review()
    }

    pub fn apply_refresh(&mut self, refreshed: Credentials) {
        let username = std::mem::take(&mut self.username);
        let ignore_child_protection_warning =
            self.ignore_child_protection_warning || refreshed.ignore_child_protection_warning;
        *self = Credentials {
            username,
            ignore_child_protection_warning,
            active: self.active,
            ..refreshed
        };
    }
}

#[derive(Clone)]
struct MicrosoftSignIn {
    access_token: String,
    refresh_token: String,
    expires: DateTime<Utc>,
    mc_access_token_expires: DateTime<Utc>,
    auth_flow: AuthFlow,
}

impl MicrosoftSignIn {
    fn new(oauth: RequestWithDate<OAuthToken>, minecraft: MinecraftToken, auth_flow: AuthFlow) -> Self {
        Self {
            access_token: minecraft.access_token,
            refresh_token: oauth.value.refresh_token,
            expires: oauth.date + Duration::seconds(oauth.value.expires_in as i64),
            mc_access_token_expires: mc_token_expiry(minecraft.expires_in),
            auth_flow,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct NoRiskCredentials {
    pub production: Option<NoRiskToken>,
    pub experimental: Option<NoRiskToken>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct NoRiskToken {
    pub value: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub domain: Option<String>,
    //TODO habs nichts hinbekommen jetzt erstmal bei jedem restart, pub expires: DateTime<Utc>,
}

impl NoRiskToken {
    pub fn issued_by(&self, backend: &str) -> bool {
        self.domain.as_deref().unwrap_or(api_base::STAGING_DOMAIN) == backend
    }
}

impl NoRiskCredentials {

    /// Gets the appropriate NoRisk token based on the experimental mode setting.
    ///
    /// # Arguments
    /// * `is_experimental` - Whether to retrieve the experimental token.
    ///
    /// # Returns
    /// A `Result` containing the token string if found, or an `AppError::NoCredentialsError`
    /// if the required token is not present.
    pub fn get_token_for_mode(&self, is_experimental: bool) -> Result<String> {
        self.current_token(is_experimental)
            .map(|token| token.value.clone())
            .ok_or_else(|| {
                error!(
                    "No NoRisk token found for {} mode.",
                    if is_experimental {
                        "experimental"
                    } else {
                        "production"
                    }
                );
                AppError::NoCredentialsError
            })
    }

    pub fn current_token(&self, is_experimental: bool) -> Option<&NoRiskToken> {
        if !is_experimental {
            return self.production.as_ref();
        }
        let backend = api_base::domain(true);
        self.experimental.as_ref().filter(|token| token.issued_by(&backend))
    }
}

#[derive(Debug, Clone, Copy)]
pub enum MinecraftAuthStep {
    GetDeviceToken,
    SisuAuthenticate,
    GetOAuthToken,
    RefreshOAuthToken,
    SisuAuthorize,
    XstsAuthorize,
    MinecraftToken,
    MinecraftEntitlements,
    MinecraftProfile,
    UsernameAvailability,
}

#[derive(thiserror::Error, Debug)]
pub enum MinecraftAuthenticationError {
    #[error("Error reading public key during generation")]
    ReadingPublicKey,
    #[error("Failed to serialize private key to PEM: {0}")]
    PEMSerialize(#[from] p256::pkcs8::Error),
    #[error("Failed to serialize body to JSON during step {step:?}: {source}")]
    SerializeBody {
        step: MinecraftAuthStep,
        #[source]
        source: serde_json::Error,
    },
    #[error(
        "Failed to deserialize response to JSON during step {step:?}: {source}. Status Code: {status_code} Body: {raw}"
    )]
    DeserializeResponse {
        step: MinecraftAuthStep,
        raw: String,
        #[source]
        source: serde_json::Error,
        status_code: reqwest::StatusCode,
    },
    #[error("Request failed during step {step:?}: {source}")]
    Request {
        step: MinecraftAuthStep,
        #[source]
        source: reqwest::Error,
    },
    #[error("Error reading XBOX Session ID header")]
    NoSessionId,
    #[error("Error reading user hash")]
    NoUserHash,
    #[error("This Microsoft account does not have a Minecraft Java Edition license. You may only have Bedrock Edition.")]
    NoMinecraftLicense,
    #[error("This Microsoft account does not have a Minecraft username yet.")]
    NoMinecraftProfile,
    #[error("{0}")]
    XboxError(String),
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct SaveDeviceToken {
    pub id: String,
    pub private_key: String,
    pub x: String,
    pub y: String,
    pub token: DeviceToken,
}

#[derive(Serialize, Deserialize, Debug)]
pub struct MinecraftLoginFlow {
    pub verifier: String,
    pub challenge: String,
    pub session_id: String,
    pub redirect_uri: String,
}

#[derive(Serialize, Deserialize, Debug)]
pub struct DirectOAuthFlow {
    pub verifier: String,
    pub challenge: String,
    pub state: String,
    pub redirect_uri: String,
    pub authorize_url: String,
}

fn publish_log_redactions(accounts: &[Credentials]) {
    let pairs: Vec<(String, String)> = accounts
        .iter()
        .map(|account| (account.username.clone(), account.id.to_string()))
        .collect();
    crate::utils::security_utils::set_known_accounts(&pairs);
}

pub fn active_needs_staging(accounts: &[Credentials]) -> bool {
    accounts.iter().any(|account| account.active && account.needs_staging())
}

fn publish_accounts(accounts: &[Credentials]) {
    publish_log_redactions(accounts);
    api_base::set_account_needs_staging(active_needs_staging(accounts));
}

#[derive(Clone)]
pub struct MinecraftAuthStore {
    accounts: Arc<RwLock<Vec<Credentials>>>,
    store_path: PathBuf,
    token: Arc<RwLock<Option<SaveDeviceToken>>>,
    awaiting_username: Arc<RwLock<Option<MicrosoftSignIn>>>,
    save_lock: Arc<Mutex<()>>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct AccountStore {
    accounts: Vec<Credentials>,
    token: Option<SaveDeviceToken>,
}

impl MinecraftAuthStore {
    pub async fn new() -> Result<Self> {
        // Create accounts directory if it doesn't exist
        let accounts_path = LAUNCHER_DIRECTORY.root_dir();
        if !accounts_path.exists() {
            std::fs::create_dir_all(&accounts_path).map_err(AppError::file_access(&accounts_path))?;
        }

        let store_path = accounts_path.join("accounts.json");
        let manager = Self {
            accounts: Arc::new(RwLock::new(Vec::new())),
            store_path: store_path,
            token: Arc::new(RwLock::new(None)),
            awaiting_username: Arc::new(RwLock::new(None)),
            save_lock: Arc::new(Mutex::new(())),
        };

        manager.load().await?;
        Ok(manager)
    }

    pub async fn load(&self) -> Result<()> {
        trace!("[Storage] Starting load operation");

        if self.store_path.try_exists().map_err(AppError::file_access(&self.store_path))? {
            trace!(
                "[Storage] Account file exists at: {}",
                self.store_path.display()
            );
            let data = read_file_content_lossy(&self.store_path).await?;
            trace!(
                "[Storage] Successfully read data, length: {} bytes",
                data.len()
            );

            let store: AccountStore = match serde_json::from_str(&data) {
                Ok(store) => store,
                Err(e) => {
                    error!(
                        "[Storage] Failed to deserialize account data: {}. The accounts.json file appears to be corrupted. Resetting to empty state.",
                        e
                    );

                    // Create new empty store - no backup needed as corrupted data is useless
                    AccountStore {
                        accounts: Vec::new(),
                        token: None,
                    }
                }
            };

            let account_count = store.accounts.len();
            let has_device_token = store.token.is_some();
            let mut accounts = self.accounts.write().await;
            *accounts = store.accounts;
            publish_accounts(&accounts);

            // Also restore saved device token
            {
                let mut token_guard = self.token.write().await;
                *token_guard = store.token;
            }
            info!(
                "[Storage] Loaded {} accounts (device token: {})",
                account_count,
                if has_device_token { "yes" } else { "no" }
            );
        } else {
            info!("[Storage] No account file found, starting with empty accounts");
        }

        Ok(())
    }

    async fn save(&self) -> Result<()> {
        // Serialize saves so concurrent callers can't interleave writes to accounts.json
        let _save_guard = self.save_lock.lock().await;
        debug!("[Storage] Starting save operation");

        let store = {
            let accounts = self.accounts.read().await;
            let device_token = self.token.read().await;
            AccountStore {
                accounts: accounts.clone(),
                token: device_token.clone(),
            }
        };
        publish_accounts(&store.accounts);
        debug!(
            "[Storage] Saving AccountStore with {} accounts to: {}",
            store.accounts.len(),
            self.store_path.display()
        );

        let data = serde_json::to_string_pretty(&store)?;
        write_atomic(&self.store_path, data).await?;
        crate::feature_flags::check_in_background();

        debug!("[Storage] Save operation completed successfully");
        Ok(())
    }

    async fn refresh_and_get_device_token(
        &self,
        current_date: DateTime<Utc>,
        force_generate: bool,
    ) -> Result<(DeviceTokenKey, DeviceToken, DateTime<Utc>, bool)> {
        info!("refresh_and_get_device_token");

        // Prefer reusing the existing key unless explicitly forced to generate a new one
        if !force_generate {
            // Read current saved device token/key once
            let saved = {
                let current_token = self.token.read().await;
                current_token.clone()
            };

            if let Some(saved_token) = saved {
                // Parse existing private key and construct the key material
                let private_key = SigningKey::from_pkcs8_pem(&saved_token.private_key)
                    .map_err(|err| MinecraftAuthenticationError::PEMSerialize(err))?;

                let key = DeviceTokenKey {
                    id: saved_token.id.clone(),
                    key: private_key,
                    x: saved_token.x.clone(),
                    y: saved_token.y.clone(),
                };

                // If the cached token is still valid, return it directly without a refresh call
                if saved_token.token.not_after > current_date {
                    return Ok((key, saved_token.token.clone(), current_date, false));
                }

                // Otherwise, request a fresh device token using the same key
                let res = device_token(&key, current_date).await?;

                // Update only the token in storage (keep the same key)
                {
                    let mut token_guard = self.token.write().await;
                    if let Some(stored) = token_guard.as_mut() {
                        stored.token = res.value.clone();
                    }
                }
                self.save().await?;

                // false indicates we reused the existing key
                return Ok((key, res.value, res.date, false));
            }
        }

        // No existing key or forced generation: create a new key and token
        let key = generate_key()?;
        let res = device_token(&key, current_date).await?;

        let new_token = SaveDeviceToken {
            id: key.id.clone(),
            private_key: key
                .key
                .to_pkcs8_pem(LineEnding::default())
                .map_err(|err| MinecraftAuthenticationError::PEMSerialize(err))?
                .to_string(),
            x: key.x.clone(),
            y: key.y.clone(),
            token: res.value.clone(),
        };

        {
            let mut token = self.token.write().await;
            *token = Some(new_token);
        }

        self.save().await?;
        // true indicates a new key was generated
        Ok((key, res.value, res.date, true))
    }

    /// Starts a direct OAuth2 flow (for Flatpak/localhost redirect)
    /// This uses the direct OAuth2 endpoint instead of SISU
    pub async fn login_begin_direct_oauth(&self, redirect_uri: &str) -> Result<DirectOAuthFlow> {
        info!("[Direct OAuth Flow] Starting direct OAuth2 login");
        
        // Generate OAuth challenge
        let verifier = generate_oauth_challenge();
        let mut hasher = sha2::Sha256::new();
        hasher.update(&verifier);
        let result = hasher.finalize();
        let challenge = BASE64_URL_SAFE_NO_PAD.encode(result);
        
        // Generate state
        let state = generate_oauth_challenge();
        
        // Build authorization URL
        let mut authorize_url = url::Url::parse(DIRECT_OAUTH_AUTHORIZE_URL)
            .map_err(|e| AppError::Other(format!("Failed to parse authorize URL: {}", e)))?;
        
        authorize_url.query_pairs_mut()
            .append_pair("client_id", DIRECT_OAUTH_CLIENT_ID)
            .append_pair("response_type", "code")
            .append_pair("redirect_uri", redirect_uri)
            .append_pair("scope", "XboxLive.signin offline_access")
            .append_pair("code_challenge", &challenge)
            .append_pair("code_challenge_method", "S256")
            .append_pair("state", &state)
            .append_pair("prompt", "select_account");
        
        info!("[Direct OAuth Flow] Generated authorization URL");
        
        Ok(DirectOAuthFlow {
            verifier,
            challenge,
            state,
            redirect_uri: redirect_uri.to_string(),
            authorize_url: authorize_url.to_string(),
        })
    }

    pub async fn login_begin(&self, redirect_uri: Option<&str>) -> Result<MinecraftLoginFlow> {
        info!("[Auth Flow] Starting login_begin process");
        let (key, token, current_date, is_new_key) =
            self.refresh_and_get_device_token(Utc::now(), false).await?;

        match begin_sisu_login(&token.token, &key, current_date, redirect_uri).await {
            Err(err) if !is_new_key => {
                info!("[Auth Flow] SISU authentication failed: {:?}", err);
                info!("[Auth Flow] Retrying with a new device token and the server's time");
                let (key, token, current_date, _) =
                    self.refresh_and_get_device_token(Utc::now(), true).await?;
                begin_sisu_login(&token.token, &key, current_date, redirect_uri).await
            }
            result => result,
        }
    }

    /// Helper method to emit login progress events
    async fn emit_login_progress_event(
        state: &Arc<crate::state::State>,
        event_id: Uuid,
        event_type: crate::state::event_state::EventType,
        message: &str,
        progress: Option<f64>,
    ) -> Result<()> {
        state.emit_event(crate::state::event_state::EventPayload {
            event_id,
            event_type,
            target_id: None,
            message: message.to_string(),
            progress,
            error: None,
        }).await
    }

    /// Helper method to emit login error events
    fn emit_login_error_event(
        state: &Arc<crate::state::State>,
        event_id: Uuid,
        error_message: String,
    ) {
        let state_clone = Arc::clone(state);
        tokio::spawn(async move {
            let _ = state_clone.emit_event(crate::state::event_state::EventPayload {
                event_id,
                event_type: crate::state::event_state::EventType::Error,
                target_id: None,
                message: error_message.clone(),
                progress: None,
                error: Some(error_message),
            }).await;
        });
    }

    /// Completes the direct OAuth2 flow with event emission (for Flatpak/localhost redirect)
    pub async fn login_finish_direct_oauth_with_events(&self, code: &str, flow: DirectOAuthFlow, event_id: Uuid) -> Result<Credentials> {
        info!("[Direct OAuth Flow] Starting login_finish_direct_oauth");
        let state = crate::state::State::get().await?;
        
        // Exchange code for access token
        info!("[Direct OAuth Flow] Exchanging code for access token");
        let oauth_token = direct_oauth_token(code, &flow.verifier, &flow.redirect_uri).await
            .map_err(|e| {
                Self::emit_login_error_event(&state, event_id, format!("Failed to exchange authorization code: {}", e));
                e
            })?;
        
        // Exchange Microsoft access token for Xbox token (RPS method, no SISU)
        info!("[Direct OAuth Flow] Exchanging Microsoft token for Xbox token");
        Self::emit_login_progress_event(
            &state,
            event_id,
            crate::state::event_state::EventType::AccountLoginExchangingXboxToken,
            "Exchanging Microsoft token for Xbox token",
            Some(50.0),
        ).await?;
        let xbox_token = xbox_authenticate_rps(&oauth_token.value.access_token).await
            .map_err(|e| {
                Self::emit_login_error_event(&state, event_id, format!("Failed to authenticate with Xbox: {}", e));
                e
            })?;
        
        // Exchange Xbox token for XSTS token
        info!("[Direct OAuth Flow] Exchanging Xbox token for XSTS token");
        Self::emit_login_progress_event(
            &state,
            event_id,
            crate::state::event_state::EventType::AccountLoginExchangingXstsToken,
            "Exchanging Xbox token for XSTS token",
            Some(60.0),
        ).await?;
        let xsts_token = xsts_authorize_direct(xbox_token).await
            .map_err(|e| {
                Self::emit_login_error_event(&state, event_id, format!("Failed to authorize XSTS token: {}", e));
                e
            })?;
        
        // Get Minecraft token
        info!("[Direct OAuth Flow] Getting Minecraft token");
        Self::emit_login_progress_event(
            &state,
            event_id,
            crate::state::event_state::EventType::AccountLoginGettingMinecraftToken,
            "Getting Minecraft access token",
            Some(70.0),
        ).await?;
        let minecraft_token = minecraft_token(xsts_token).await
            .map_err(|e| {
                Self::emit_login_error_event(&state, event_id, format!("Failed to get Minecraft token: {}", e));
                e
            })?;
        
        // Check entitlements
        info!("[Direct OAuth Flow] Checking Minecraft entitlements");
        Self::emit_login_progress_event(
            &state,
            event_id,
            crate::state::event_state::EventType::AccountLoginCheckingEntitlements,
            "Checking Minecraft entitlements",
            Some(80.0),
        ).await?;
        minecraft_entitlements(&minecraft_token.access_token).await
            .map_err(|e| {
                Self::emit_login_error_event(&state, event_id, format!("Failed to check Minecraft entitlements: {}", e));
                e
            })?;
        
        // Get profile
        info!("[Direct OAuth Flow] Fetching Minecraft profile");
        Self::emit_login_progress_event(
            &state,
            event_id,
            crate::state::event_state::EventType::AccountLoginFetchingProfile,
            "Fetching Minecraft profile",
            Some(90.0),
        ).await?;
        let credentials = self
            .finish_sign_in(MicrosoftSignIn::new(oauth_token, minecraft_token, AuthFlow::Direct))
            .await
            .map_err(|e| {
                Self::emit_login_error_event(&state, event_id, format!("Failed to fetch Minecraft profile: {}", e));
                e
            })?;
        info!("[Direct OAuth Flow] Login process completed successfully (auth_flow: Direct)");
        
        Ok(credentials)
    }

    pub async fn login_finish(&self, code: &str, flow: MinecraftLoginFlow) -> Result<Credentials> {
        info!("[Auth Flow] Starting login_finish process");
        info!("[Auth Flow] Refreshing device token");
        let (key, token, _, _) = self.refresh_and_get_device_token(Utc::now(), false).await?;

        info!("[Auth Flow] Getting OAuth token");
        let oauth_token = oauth_token(code, &flow.verifier).await?;

        info!("[Auth Flow] Authorizing with SISU");
        let sisu_authorize = sisu_authorize(
            Some(&flow.session_id),
            &oauth_token.value.access_token,
            &token.token,
            &key,
            oauth_token.date,
        )
        .await?;

        info!("[Auth Flow] Authorizing with XSTS");
        let xbox_token = xsts_authorize(
            sisu_authorize.value,
            &token.token,
            &key,
            sisu_authorize.date,
        )
        .await?;

        info!("[Auth Flow] Getting Minecraft token");
        let minecraft_token = minecraft_token(xbox_token.value).await?;

        info!("[Auth Flow] Checking Minecraft entitlements");
        minecraft_entitlements(&minecraft_token.access_token).await?;

        info!("[Auth Flow] Fetching Minecraft profile");
        let credentials = self
            .finish_sign_in(MicrosoftSignIn::new(oauth_token, minecraft_token, AuthFlow::Sisu))
            .await?;
        info!("[Auth Flow] Login process completed successfully (auth_flow: Sisu)");

        Ok(credentials)
    }

    async fn finish_sign_in(&self, sign_in: MicrosoftSignIn) -> Result<Credentials> {
        match minecraft_profile(&sign_in.access_token).await {
            Ok(profile) => self.store_sign_in(sign_in, profile).await,
            Err(MinecraftAuthenticationError::NoMinecraftProfile) => {
                info!("[Auth Flow] Account has no Minecraft username yet, waiting for the user to choose one");
                *self.awaiting_username.write().await = Some(sign_in);
                Err(MinecraftAuthenticationError::NoMinecraftProfile.into())
            }
            Err(e) => Err(e.into()),
        }
    }

    async fn store_sign_in(&self, sign_in: MicrosoftSignIn, profile: MinecraftProfile) -> Result<Credentials> {
        let id = profile.id;
        let existing = self.get_account_by_id(id).await?;
        let credentials = Credentials {
            id,
            active: true,
            username: profile.name,
            access_token: sign_in.access_token,
            refresh_token: sign_in.refresh_token,
            expires: sign_in.expires,
            norisk_credentials: existing.as_ref().map_or(
                NoRiskCredentials { production: None, experimental: None },
                |a| a.norisk_credentials.clone(),
            ),
            ignore_child_protection_warning: existing
                .as_ref()
                .is_some_and(|a| a.ignore_child_protection_warning),
            auth_flow: Some(sign_in.auth_flow),
            mc_access_token_expires: Some(sign_in.mc_access_token_expires),
            twitch_token: existing.and_then(|a| a.twitch_token),
            review_code: None,
        };

        self.rename_account(id, &credentials.username).await?;
        self.update_or_insert(credentials.clone()).await?;
        self.cancel_username_setup().await;
        Ok(credentials)
    }

    pub async fn is_awaiting_username(&self) -> bool {
        self.awaiting_username.read().await.is_some()
    }

    pub async fn cancel_username_setup(&self) {
        *self.awaiting_username.write().await = None;
    }

    async fn sign_in_awaiting_username(&self) -> Result<MicrosoftSignIn> {
        self.awaiting_username
            .read()
            .await
            .clone()
            .ok_or(AppError::NoCredentialsError)
    }

    pub async fn check_username(&self, username: &str) -> Result<UsernameAvailability> {
        require_valid_username(username)?;
        let sign_in = self.sign_in_awaiting_username().await?;
        Ok(username_availability(&sign_in.access_token, username).await?)
    }

    pub async fn choose_username(&self, username: &str) -> Result<Credentials> {
        require_valid_username(username)?;
        let sign_in = self.sign_in_awaiting_username().await?;
        let profile = match create_minecraft_profile(&sign_in.access_token, username).await {
            Ok(profile) => profile,
            Err(e) => {
                warn!("[Auth Flow] Creating the Minecraft profile failed: {}", e);
                minecraft_profile(&sign_in.access_token).await.map_err(|_| e)?
            }
        };
        self.store_sign_in(sign_in, profile).await
    }

    async fn rename_account(&self, id: Uuid, username: &str) -> Result<()> {
        {
            let mut accounts = self.accounts.write().await;
            let Some(account) = accounts
                .iter_mut()
                .find(|acc| acc.id == id && acc.username != username)
            else {
                return Ok(());
            };
            info!("[Account Manager] The Minecraft name of account {} changed", id);
            account.username = username.to_string();
        }
        self.save().await?;
        if let Err(e) = State::get().await?.event_state.accounts_renamed().await {
            warn!("[Account Manager] Could not announce the new account name: {}", e);
        }
        Ok(())
    }

    pub async fn sync_usernames(&self) -> Result<()> {
        let api = MinecraftApiService::new();
        for account in self.get_all_accounts().await? {
            if account.is_review() {
                continue;
            }
            match api.get_user_profile(&account.id.simple().to_string()).await {
                Ok(profile) => self.rename_account(account.id, &profile.name).await?,
                Err(e) => debug!("[Account Manager] Could not look up the name of {}: {}", account.id, e),
            }
        }
        Ok(())
    }

    pub async fn login_review(&self, code: &str) -> Result<Credentials> {
        let system_id = norisk_system_id().await?;
        let login = NoRiskApi::review_login(code, &system_id, true).await?;
        let credentials = review_credentials(login, code, true, Utc::now());
        self.update_or_insert(credentials.clone()).await?;
        info!("[Review Login] Review account signed in");
        Ok(credentials)
    }

    pub fn norisk_token_needs_refresh(creds: &Credentials, experimental_mode: bool) -> bool {
        let Some(token) = creds.norisk_credentials.current_token(experimental_mode) else {
            debug!("[Token Refresh] No token found for the selected backend");
            return true;
        };
        if experimental_mode && token.domain.is_none() {
            info!("[Token Refresh] Token was saved before staging moved");
            return true;
        }

        let key = DecodingKey::from_secret(&[]);
        let mut validation = Validation::new(Algorithm::HS256);
        validation.insecure_disable_signature_validation();
        validation.validate_exp = false;
        match decode::<NoRiskTokenClaims>(&token.value, &key, &validation) {
            Ok(data) => {
                trace!(
                    "[Token Refresh] Token expiration check - Expires at: {}",
                    data.claims.exp
                );
                if (data.claims.exp as i64) <= (Utc::now() + Duration::minutes(5)).timestamp() {
                    info!("[Token Refresh] NoRisk token expired or about to expire");
                    return true;
                }
                if data.claims.username != creds.username {
                    info!(
                        "[Token Refresh] Username mismatch detected - Old: {}, New: {}",
                        data.claims.username, creds.username
                    );
                    return true;
                }
                false
            }
            Err(error) => {
                info!("[Token Refresh] Error decoding token: {:?}", error);
                true
            }
        }
    }

    /// Returns the (possibly refreshed) credentials plus whether they actually changed,
    /// so callers can skip redundant persistence when nothing was updated.
    pub(crate) async fn refresh_norisk_token_if_necessary(
        &self,
        creds: &Credentials,
        force_update: bool,
        experimental_mode: bool,
    ) -> Result<(Credentials, bool)> {
        trace!(
            "[Token Refresh] Starting NoRisk token refresh check for user: {}",
            creds.username
        );
        let maybe_update = !force_update && Self::norisk_token_needs_refresh(creds, experimental_mode);

        if force_update || maybe_update {
            let _refreshing = NORISK_TOKEN_REFRESH.lock().await;
            if !force_update {
                if let Some(stored) = self.get_account_by_id(creds.id).await? {
                    if !Self::norisk_token_needs_refresh(&stored, experimental_mode) {
                        return Ok((stored, true));
                    }
                }
            }

            let system_id = norisk_system_id().await?;

            info!(
                "[Token Refresh] Refreshing token - Force: {}, Maybe: {}, SystemID: {}",
                force_update, maybe_update, system_id
            );

            // Use NoRiskApi for token refresh with proper error handling
            info!("[NoRisk Token] Starting token refresh using NoRiskApi");

            // Use the experimental_mode parameter instead of hardcoded value
            info!(
                "[NoRisk Token] Mode: {}",
                if experimental_mode {
                    "Experimental"
                } else {
                    "Production"
                }
            );

            info!("[NoRisk Token] Account is known to have child protection enabled: {}", creds.ignore_child_protection_warning);

            let backend = api_base::domain(experimental_mode);
            let refreshed = match (creds.is_review(), creds.review_code.as_deref()) {
                (true, Some(code)) => NoRiskApi::review_login(code, &system_id, experimental_mode)
                    .await
                    .map(|login| NoRiskToken { value: login.value, domain: None }),
                (true, None) => Err(AppError::AccountError("Review account without code".to_string())),
                (false, _) => {
                    NoRiskApi::refresh_norisk_token_v3(
                        &system_id,
                        &creds.username,
                        &creds.access_token,
                        &creds.id.to_string().replace("-", ""),
                        true,
                        experimental_mode,
                    )
                    .await
                }
            };
            match refreshed {
                Ok(norisk_token) => {
                    info!("[NoRisk Token] Successfully refreshed token");
                    let norisk_token = NoRiskToken {
                        domain: Some(backend),
                        ..norisk_token
                    };
                    let mut copied_credentials = creds.clone();

                    if experimental_mode {
                        info!("[NoRisk Token] Storing token in experimental credentials");
                        copied_credentials.norisk_credentials.experimental = Some(norisk_token);
                    } else {
                        info!("[NoRisk Token] Storing token in production credentials");
                        copied_credentials.norisk_credentials.production = Some(norisk_token);
                    }

                    // reset child protection warning flag on successful token refresh
                    copied_credentials.ignore_child_protection_warning = false;

                    // Update the account in storage
                    info!("[NoRisk Token] Updating account in storage");
                    let stored = self.store_refreshed(copied_credentials).await?;

                    info!("[Token Refresh] Token refresh completed successfully");
                    Ok((stored, true))
                }
                Err(e) => {
                    info!("[NoRisk Token] Token refresh failed: {:?}", e);
                    info!("[NoRisk Token] Falling back to original credentials");
                    // Return the original credentials if token refresh fails
                    let creds_mut =  &mut creds.clone();
                    let mut changed = false;
                    if e.to_string().contains("InsufficientPrivilegesException") && e.to_string().contains("/session/minecraft/join") {
                        info!("[NoRisk Token] Detected child protection restriction, setting ignore_child_protection_warning to true");
                        changed = !creds_mut.ignore_child_protection_warning;
                        creds_mut.ignore_child_protection_warning = true;
                    }
                    Ok((creds_mut.clone(), changed))
                }
            }
        } else {
            debug!("[Token Refresh] Token is still valid, no refresh needed");
            Ok((creds.clone(), false))
        }
    }

    async fn refresh_token_and_username(&self, creds: &Credentials) -> Result<Option<Credentials>> {
        let Some(mut refreshed) = self.refresh_token(creds).await? else {
            return Ok(None);
        };
        match minecraft_profile(&refreshed.access_token).await {
            Ok(profile) => {
                self.rename_account(refreshed.id, &profile.name).await?;
                refreshed.username = profile.name;
            }
            Err(e) => warn!("[Token Refresh] Could not read the current name, keeping the old one: {}", e),
        }
        Ok(Some(refreshed))
    }

    async fn refresh_token(&self, creds: &Credentials) -> Result<Option<Credentials>> {
        info!(
            "[Token Refresh] Starting token refresh for account: {} (auth_flow: {:?})",
            creds.username, creds.auth_flow
        );
        let cred_id = creds.id;
        let profile_name = creds.username.clone();

        // Use the stored auth_flow to determine which refresh method to use
        // For backwards compatibility, None defaults to trying Direct first, then SISU
        match creds.auth_flow {
            Some(AuthFlow::Direct) => {
                info!("[Token Refresh] Using Direct OAuth flow");
                self.refresh_token_direct(creds, cred_id, profile_name).await
            }
            Some(AuthFlow::Review) => Ok(Some(creds.clone())),
            Some(AuthFlow::Sisu) => {
                info!("[Token Refresh] Using SISU flow");
                self.refresh_token_sisu(creds, cred_id, profile_name).await
            }
            None => {
                // Backwards compatibility: try SISU first (default), then Direct
                info!("[Token Refresh] No auth_flow stored, trying SISU first (default)...");
                match self.refresh_token_sisu(creds, cred_id, profile_name.clone()).await {
                    Ok(result) => Ok(result),
                    Err(sisu_err) => {
                        if let Some(reason) = keep_cached_credentials_reason(&sisu_err) {
                            info!("[Token Refresh] SISU flow failed ({}); skipping Direct fallback", reason);
                            return Err(sisu_err);
                        }
                        info!("[Token Refresh] SISU flow failed: {:?}, trying Direct...", sisu_err);
                        self.refresh_token_direct(creds, cred_id, profile_name).await
                    }
                }
            }
        }
    }

    /// Refresh token using Direct OAuth flow (browser-based login)
    async fn refresh_token_direct(&self, creds: &Credentials, cred_id: Uuid, profile_name: String) -> Result<Option<Credentials>> {
        info!("[Token Refresh] Getting OAuth refresh token (Direct flow)");
        let oauth_token = oauth_refresh_direct(&creds.refresh_token).await?;

        info!("[Token Refresh] Getting Xbox token (direct via RPS)");
        let xbox_token = xbox_authenticate_rps(&oauth_token.value.access_token).await?;

        info!("[Token Refresh] Authorizing with XSTS (direct)");
        let xsts_token = xsts_authorize_direct(xbox_token).await?;

        info!("[Token Refresh] Getting Minecraft token");
        let minecraft_token = minecraft_token(xsts_token).await?;

        info!("[Token Refresh] Creating new credentials");
        let val = Credentials {
            id: cred_id,
            username: profile_name,
            access_token: minecraft_token.access_token,
            refresh_token: oauth_token.value.refresh_token,
            expires: oauth_token.date + Duration::seconds(oauth_token.value.expires_in as i64),
            norisk_credentials: creds.norisk_credentials.clone(),
            active: creds.active,
            ignore_child_protection_warning: creds.ignore_child_protection_warning,
            auth_flow: Some(AuthFlow::Direct),
            mc_access_token_expires: Some(mc_token_expiry(minecraft_token.expires_in)),
            twitch_token: creds.twitch_token.clone(),
            review_code: None,
        };

        info!("[Token Refresh] Updating account in storage");
        let stored = self.store_refreshed(val).await?;
        info!("[Token Refresh] Token refresh completed successfully (Direct flow)");

        Ok(Some(stored))
    }

    /// Refresh token using SISU flow (device flow)
    async fn refresh_token_sisu(&self, creds: &Credentials, cred_id: Uuid, profile_name: String) -> Result<Option<Credentials>> {
        info!("[Token Refresh] Getting OAuth refresh token (SISU flow)");
        let oauth_token = oauth_refresh(&creds.refresh_token).await?;

        info!("[Token Refresh] Refreshing device token");
        let (key, token, current_date, _) = self
            .refresh_and_get_device_token(oauth_token.date, false)
            .await?;

        info!("[Token Refresh] Authorizing with SISU");
        let sisu_authorize = sisu_authorize(
            None,
            &oauth_token.value.access_token,
            &token.token,
            &key,
            current_date,
        )
        .await?;

        info!("[Token Refresh] Authorizing with XSTS");
        let xbox_token = xsts_authorize(
            sisu_authorize.value,
            &token.token,
            &key,
            sisu_authorize.date,
        )
        .await?;

        info!("[Token Refresh] Getting Minecraft token");
        let minecraft_token = minecraft_token(xbox_token.value).await?;

        info!("[Token Refresh] Creating new credentials");
        let val = Credentials {
            id: cred_id,
            username: profile_name,
            access_token: minecraft_token.access_token,
            refresh_token: oauth_token.value.refresh_token,
            expires: oauth_token.date + Duration::seconds(oauth_token.value.expires_in as i64),
            norisk_credentials: creds.norisk_credentials.clone(),
            active: creds.active,
            ignore_child_protection_warning: creds.ignore_child_protection_warning,
            auth_flow: Some(AuthFlow::Sisu),
            mc_access_token_expires: Some(mc_token_expiry(minecraft_token.expires_in)),
            twitch_token: creds.twitch_token.clone(),
            review_code: None,
        };

        info!("[Token Refresh] Updating account in storage");
        let stored = self.store_refreshed(val).await?;
        info!("[Token Refresh] Token refresh completed successfully (SISU flow)");

        Ok(Some(stored))
    }

    pub async fn get_account_by_id(&self, id: Uuid) -> Result<Option<Credentials>> {
        let accounts = self.accounts.read().await;
        Ok(accounts.iter().find(|acc| acc.id == id).cloned())
    }

    /// Gets an account by ID and refreshes its tokens if necessary.
    /// 
    /// This method retrieves an account by its ID, refreshes Microsoft and NoRisk tokens
    /// if needed, updates the account in storage, and returns the refreshed credentials.
    /// 
    /// # Arguments
    /// * `id` - The UUID of the account to retrieve
    /// * `experimental_mode` - Whether to use experimental mode for NoRisk token refresh
    /// 
    /// # Returns
    /// * `Ok(Some(Credentials))` - The refreshed account credentials
    /// * `Ok(None)` - Account not found
    /// * `Err` - Error during retrieval or refresh
    pub async fn get_account_by_id_with_refresh(
        &self,
        id: Uuid,
        experimental_mode: bool,
    ) -> Result<Option<Credentials>> {
        info!(
            "[Account Manager] Getting account by ID with refresh: {}",
            id
        );

        // Get the account from storage
        let account = self.get_account_by_id(id).await?;

        if let Some(creds) = account {
            info!(
                "[Account Manager] Found account: {}. Refreshing tokens.",
                creds.username
            );

            // Refresh tokens if needed
            let updated_account = self
                .update_norisk_and_microsoft_token(&creds, experimental_mode)
                .await?;

            if let Some(updated) = updated_account {
                Ok(Some(self.store_refreshed(updated).await?))
            } else {
                debug!("[Account Manager] Token refresh returned None, using original credentials");
                Ok(Some(creds))
            }
        } else {
            info!("[Account Manager] Account with ID {} not found", id);
            Ok(None)
        }
    }

    async fn store_refreshed(&self, refreshed: Credentials) -> Result<Credentials> {
        let stored = {
            let mut accounts = self.accounts.write().await;
            match accounts.iter_mut().find(|acc| acc.id == refreshed.id) {
                Some(existing) => {
                    existing.apply_refresh(refreshed);
                    existing.clone()
                }
                None => refreshed,
            }
        };
        self.save().await?;
        Ok(stored)
    }

    pub async fn update_or_insert(&self, credentials: Credentials) -> Result<()> {
        debug!("[Account Manager] Starting account update/insert operation");
        debug!("[Account Manager] Account ID: {}", credentials.id);
        debug!("[Account Manager] Username: {}", credentials.username);

        {
            let mut accounts = self.accounts.write().await;
            let activate = credentials.active;

            // If new credentials are active, deactivate all other accounts first
            if activate {
                debug!("[Account Manager] New account is active, deactivating all other accounts");
                for account in accounts.iter_mut() {
                    account.active = false;
                }
            }

            // Wenn der Account existiert, aktualisiere ihn
            if let Some(existing) = accounts.iter_mut().find(|acc| acc.id == credentials.id) {
                debug!("[Account Manager] Found existing account, updating credentials");
                existing.apply_refresh(credentials);
                existing.active |= activate;
                info!("[Account Manager] Account successfully updated");
            } else {
                // Wenn der Account nicht existiert, füge ihn hinzu
                debug!("[Account Manager] No existing account found, creating new account");
                accounts.push(credentials);
                info!("[Account Manager] New account successfully created");
            }
        } // Write-Lock wird hier automatisch freigegeben

        debug!("[Account Manager] Saving account changes to storage");
        self.save().await?;
        debug!("[Account Manager] Account changes successfully saved");

        Ok(())
    }

    pub async fn set_twitch_token(&self, id: Uuid, token: Option<TwitchToken>) -> Result<()> {
        {
            let mut accounts = self.accounts.write().await;
            let account = accounts
                .iter_mut()
                .find(|acc| acc.id == id)
                .ok_or_else(|| AppError::AccountError(format!("Account with ID {} not found", id)))?;
            account.twitch_token = token;
        }
        self.save().await
    }

    pub async fn ensure_fresh_twitch_token(&self, id: Uuid) -> Result<()> {
        static REFRESHING: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
        let _guard = REFRESHING.lock().await;

        let Some(current) = self.get_account_by_id(id).await?.and_then(|a| a.twitch_token) else {
            return Ok(());
        };
        if !current.needs_refresh() {
            return Ok(());
        }

        info!("[Twitch] Stored token for account {} is stale, refreshing", id);
        match twitch_auth::refresh_token(&current.refresh_token).await {
            RefreshOutcome::Refreshed(refreshed) => self.set_twitch_token(id, Some(*refreshed)).await,
            RefreshOutcome::Rejected(reason) => {
                error!("[Twitch] Refresh token for account {} is no longer valid ({}). Clearing link.", id, reason);
                self.set_twitch_token(id, None).await
            }
            RefreshOutcome::Transient(reason) => {
                warn!("[Twitch] Could not refresh account {} ({}), keeping the link for the next attempt", id, reason);
                Ok(())
            }
        }
    }

    pub async fn adopt_rotated_twitch_token(&self, id: Uuid, token: TwitchToken) -> Result<bool> {
        {
            let mut accounts = self.accounts.write().await;
            let Some(account) = accounts.iter_mut().find(|acc| acc.id == id) else {
                return Ok(false);
            };
            match &account.twitch_token {
                Some(current) if token.expires > current.expires => account.twitch_token = Some(token),
                _ => return Ok(false),
            }
        }
        self.save().await?;
        Ok(true)
    }

    pub async fn update_norisk_and_microsoft_token(
        &self,
        creds: &Credentials,
        experimental_mode: bool,
    ) -> Result<Option<Credentials>> {
        trace!(
            "[Token Check] Starting token validation check for user: {}",
            creds.username
        );
        trace!(
            "[Token Check] Microsoft token expires at: {}",
            creds.expires
        );

        let in_game = is_account_in_game(creds.id).await?;
        if mc_token_stale(creds, in_game) {
            let _refreshing = MC_TOKEN_REFRESH.lock().await;
            if let Some(stored) = self.get_account_by_id(creds.id).await? {
                if !mc_token_stale(&stored, in_game) {
                    return Ok(Some(stored));
                }
            }
            if is_refresh_paused(creds.id) {
                return Ok(None);
            }

            info!("[Token Check] Minecraft token stale or nearing expiry, initiating proactive refresh");
            let old_credentials = creds.clone();

            let res = self.refresh_token_and_username(&old_credentials).await;

            match res {
                Ok(val) => {
                    return if val.is_some() {
                        info!("[Token Check] Successfully refreshed Microsoft token");
                        // Microsoft token was refreshed, so credentials changed either way
                        let (refreshed, _) = self
                            .refresh_norisk_token_if_necessary(
                                &val.unwrap().clone(),
                                false,
                                experimental_mode,
                            )
                            .await?;
                        Ok(Some(refreshed))
                    } else {
                        info!("[Token Check] Failed to refresh Microsoft token - No credentials found");
                        Err(AppError::NoCredentialsError)
                    };
                }
                Err(err) => {
                    if let Some(reason) = keep_cached_credentials_reason(&err) {
                        info!(
                            "[Token Check] {} during refresh, using cached credentials",
                            reason
                        );
                        if is_offline_error(&err) {
                            emit_offline_mode(&creds.username).await;
                        }
                        pause_refresh(creds.id, refresh_pause(&err));
                        return Ok(None);
                    }
                    info!("[Token Check] Error during token refresh: {:?}", err);
                    Err(err)
                }
            }
        } else {
            debug!("[Token Check] Microsoft token valid until {}", creds.expires);
            if creds.ignore_child_protection_warning {
                debug!("[Token Check] Skipping NoRisk token check due to child protection warning ignore flag");
                Ok(None)
            } else {
                trace!("[Token Check] Checking NoRisk token status");
                let (refreshed, changed) = self
                    .refresh_norisk_token_if_necessary(&creds.clone(), false, experimental_mode)
                    .await?;
                if changed {
                    Ok(Some(refreshed))
                } else {
                    // Nothing changed — signal callers to skip the redundant save
                    Ok(None)
                }
            }
        }
    }

    pub async fn get_active_account(&self) -> Result<Option<Credentials>> {
        trace!("[Account Manager] Starting get_active_account process");

        // Get the global state to check the experimental mode
        let state = crate::state::State::get().await?;
        let is_experimental = state.config_manager.is_experimental_mode().await;
        trace!(
            "[Account Manager] Global experimental mode is: {}",
            is_experimental
        );

        // Zuerst nur lesen um den aktiven Account zu finden
        let active_account = {
            trace!("[Account Manager] Acquiring read lock to find active account");
            let accounts = self.accounts.read().await;
            trace!("[Account Manager] Successfully acquired read lock");
            let account = accounts.iter().find(|acc| acc.active).cloned();
            trace!(
                "[Account Manager] Active account found: {}",
                account.is_some()
            );
            account
        };

        if let Some(account) = active_account {
            trace!(
                "[Account Manager] Refreshing credentials for active account: {}",
                account.username
            );
            // Refresh credentials if needed
            let updated_account = self
                .update_norisk_and_microsoft_token(&account, is_experimental)
                .await?;

            if let Some(updated) = updated_account {
                Ok(Some(self.store_refreshed(updated).await?))
            } else {
                Ok(Some(account))
            }
        } else {
            debug!("[Account Manager] No active account found, checking for any accounts");

            // Wenn kein Account aktiv ist, aber Accounts existieren, setze den ersten als aktiv
            let first_account = {
                let mut accounts = self.accounts.write().await;
                if let Some(first_account) = accounts.first_mut() {
                    info!(
                        "[Account Manager] Setting first account as active: {}",
                        first_account.username
                    );
                    first_account.active = true;
                    Some(first_account.clone())
                } else {
                    None
                }
            }; // Write-Lock wird hier freigegeben

            if let Some(account) = first_account {
                debug!("[Account Manager] Saving changes");
                self.save().await?;
                debug!("[Account Manager] Successfully saved changes");
                Ok(Some(account))
            } else {
                info!("[Account Manager] No accounts found at all");
                Ok(None)
            }
        }
    }

    pub async fn remove_account(&self, id: Uuid) -> Result<()> {
        debug!("[Account Manager] Starting account removal for ID: {}", id);

        {
            debug!("[Account Manager] Acquiring write lock for account removal");
            let mut accounts = self.accounts.write().await;
            debug!("[Account Manager] Successfully acquired write lock");

            let known = accounts.len();
            accounts.retain(|acc| acc.id != id);

            if accounts.len() == known {
                info!("[Account Manager] Warning: No account found with ID {}", id);
            } else {
                info!("[Account Manager] Successfully removed account");
            }
            debug!("[Account Manager] Releasing write lock");
        }

        debug!("[Account Manager] Saving changes after account removal");
        self.save().await?;
        debug!("[Account Manager] Successfully saved changes");

        Ok(())
    }

    pub async fn move_account(&self, id: Uuid, to_index: usize) -> Result<()> {
        {
            let mut accounts = self.accounts.write().await;
            let Some(from) = accounts.iter().position(|acc| acc.id == id) else {
                return Ok(());
            };
            let to = to_index.min(accounts.len() - 1);
            if from == to {
                return Ok(());
            }
            let account = accounts.remove(from);
            accounts.insert(to, account);
        }
        self.save().await
    }

    pub async fn get_all_accounts(&self) -> Result<Vec<Credentials>> {
        trace!("[Account Manager] Starting get_all_accounts operation");

        trace!("[Account Manager] Acquiring read lock");
        let accounts = self.accounts.read().await;
        trace!("[Account Manager] Successfully acquired read lock");

        trace!("[Account Manager] Found {} accounts", accounts.len());
        let accounts_clone = accounts.clone();

        trace!("[Account Manager] Returning all accounts");
        Ok(accounts_clone)
    }

    pub async fn set_active_account(&self, account_id: Uuid) -> Result<()> {
        debug!("[Account Manager] Starting set_active_account operation");
        info!("[Account Manager] Setting account {} as active", account_id);

        {
            debug!("[Account Manager] Acquiring write lock");
            let mut accounts = self.accounts.write().await;
            debug!("[Account Manager] Successfully acquired write lock");

            // Set all accounts to inactive first
            debug!("[Account Manager] Deactivating all accounts");
            for account in accounts.iter_mut() {
                account.active = false;
            }

            // Find and set the specified account as active
            if let Some(account) = accounts.iter_mut().find(|acc| acc.id == account_id) {
                debug!("[Account Manager] Found account, setting as active");
                account.active = true;
            } else {
                info!("[Account Manager] Warning: Account not found");
                return Err(AppError::AccountError(format!(
                    "Account with ID {} not found",
                    account_id
                )));
            }

            debug!("[Account Manager] Releasing write lock");
        } // Write-Lock wird hier freigegeben

        debug!("[Account Manager] Saving changes");
        self.save().await?;
        debug!("[Account Manager] Successfully saved changes");

        Ok(())
    }
}

const MICROSOFT_CLIENT_ID: &str = "00000000402b5328";
const AUTH_REPLY_URL: &str = "https://login.live.com/oauth20_desktop.srf";
const REQUESTED_SCOPE: &str = "service::user.auth.xboxlive.com::MBI_SSL";

// Alternative Client-ID for direct OAuth2 flow (supports localhost redirect)
const DIRECT_OAUTH_CLIENT_ID: &str = "e16699bb-2aa8-46da-b5e3-45cbcce29091";
const DIRECT_OAUTH_AUTHORIZE_URL: &str = "https://login.microsoftonline.com/consumers/oauth2/v2.0/authorize";
const DIRECT_OAUTH_TOKEN_URL: &str = "https://login.microsoftonline.com/consumers/oauth2/v2.0/token";

const AUTH_REQUEST_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(20);
const REFRESH_RETRY_PAUSE: std::time::Duration = std::time::Duration::from_secs(5);
const RATE_LIMIT_PAUSE: std::time::Duration = std::time::Duration::from_secs(5 * 60);

static MC_TOKEN_REFRESH: Mutex<()> = Mutex::const_new(());
static NORISK_TOKEN_REFRESH: Mutex<()> = Mutex::const_new(());
static REFRESH_PAUSED_UNTIL: Lazy<std::sync::Mutex<HashMap<Uuid, std::time::Instant>>> =
    Lazy::new(Default::default);

pub fn review_credentials(
    login: ReviewLogin,
    code: &str,
    experimental_mode: bool,
    now: DateTime<Utc>,
) -> Credentials {
    let token = Some(NoRiskToken {
        value: login.value,
        domain: Some(api_base::domain(experimental_mode)),
    });
    let (production, experimental) = if experimental_mode { (None, token) } else { (token, None) };
    Credentials {
        id: login.uuid,
        username: login.username,
        access_token: String::new(),
        refresh_token: String::new(),
        expires: now,
        norisk_credentials: NoRiskCredentials { production, experimental },
        active: true,
        ignore_child_protection_warning: false,
        auth_flow: Some(AuthFlow::Review),
        mc_access_token_expires: None,
        twitch_token: None,
        review_code: Some(code.to_string()),
    }
}

pub async fn norisk_system_id() -> Result<String> {
    #[cfg(desktop)]
    let hwid = IdBuilder::new(Encryption::SHA256)
        .add_component(HWIDComponent::SystemID)
        .build("NRC")
        .map_err(|e| AppError::Other(format!("HWID Error {:?}", e)))?;
    #[cfg(mobile)]
    let hwid = mobile_install_id().await?;

    use sha2::{Digest, Sha256};
    let mut hasher = Sha256::new();
    hasher.update(b"norisk-device-salt");
    hasher.update(&hwid);
    Ok(format!("{:x}", hasher.finalize()))
}

pub fn mc_token_stale(creds: &Credentials, in_game: bool) -> bool {
    let renew_before_expiry = if in_game { Duration::zero() } else { Duration::hours(12) };
    !creds.is_review()
        && creds
            .mc_access_token_expires
            .is_none_or(|expires| expires <= Utc::now() + renew_before_expiry)
}

#[cfg(desktop)]
async fn is_account_in_game(id: Uuid) -> Result<bool> {
    Ok(State::get().await?.process_manager.is_account_in_game(id).await)
}

#[cfg(mobile)]
async fn is_account_in_game(_id: Uuid) -> Result<bool> {
    Ok(false)
}

pub fn refresh_pause(err: &AppError) -> std::time::Duration {
    match err {
        AppError::MinecraftAuthenticationError(MinecraftAuthenticationError::DeserializeResponse {
            status_code: StatusCode::TOO_MANY_REQUESTS,
            ..
        }) => RATE_LIMIT_PAUSE,
        _ => REFRESH_RETRY_PAUSE,
    }
}

fn is_refresh_paused(id: Uuid) -> bool {
    REFRESH_PAUSED_UNTIL
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .get(&id)
        .is_some_and(|until| std::time::Instant::now() < *until)
}

fn pause_refresh(id: Uuid, pause: std::time::Duration) {
    REFRESH_PAUSED_UNTIL
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .insert(id, std::time::Instant::now() + pause);
}

pub struct RequestWithDate<T> {
    pub date: DateTime<Utc>,
    pub value: T,
}

// flow steps
#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "PascalCase")]
pub struct DeviceToken {
    pub issue_instant: DateTime<Utc>,
    pub not_after: DateTime<Utc>,
    pub token: String,
    pub display_claims: HashMap<String, serde_json::Value>,
}

pub async fn device_token(
    key: &DeviceTokenKey,
    current_date: DateTime<Utc>,
) -> Result<RequestWithDate<DeviceToken>> {
    let res = send_signed_request(
        None,
        "https://device.auth.xboxlive.com/device/authenticate",
        "/device/authenticate",
        json!({
            "Properties": {
                "AuthMethod": "ProofOfPossession",
                "Id": format!("{{{}}}", key.id.to_uppercase()),
                "DeviceType": "Win32",
                "Version": "10.16.0",
                "ProofKey": {
                    "kty": "EC",
                    "x": key.x,
                    "y": key.y,
                    "crv": "P-256",
                    "alg": "ES256",
                    "use": "sig"
                }
            },
            "RelyingParty": "http://auth.xboxlive.com",
            "TokenType": "JWT"

        }),
        key,
        MinecraftAuthStep::GetDeviceToken,
        current_date,
    )
    .await?;

    Ok(RequestWithDate {
        date: res.current_date,
        value: res.body,
    })
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct RedirectUri {
    pub msa_oauth_redirect: String,
}

async fn begin_sisu_login(
    token: &str,
    key: &DeviceTokenKey,
    current_date: DateTime<Utc>,
    redirect_uri: Option<&str>,
) -> Result<MinecraftLoginFlow> {
    let verifier = generate_oauth_challenge();
    let challenge = BASE64_URL_SAFE_NO_PAD.encode(sha2::Sha256::digest(&verifier));

    let (session_id, redirect_uri) =
        sisu_authenticate(token, &challenge, key, current_date, redirect_uri).await?;
    info!(
        "[Auth Flow] SISU authentication successful, session ID: {}",
        crate::utils::security_utils::mask_identifier(&session_id)
    );

    Ok(MinecraftLoginFlow {
        verifier,
        challenge,
        session_id,
        redirect_uri: redirect_uri.value.msa_oauth_redirect,
    })
}

async fn sisu_authenticate(
    token: &str,
    challenge: &str,
    key: &DeviceTokenKey,
    current_date: DateTime<Utc>,
    redirect_uri: Option<&str>,
) -> Result<(String, RequestWithDate<RedirectUri>)> {
    let redirect_uri_value = redirect_uri.unwrap_or(AUTH_REPLY_URL);
    let res = send_signed_request::<RedirectUri>(
        None,
        "https://sisu.xboxlive.com/authenticate",
        "/authenticate",
        json!({
          "AppId": MICROSOFT_CLIENT_ID,
          "DeviceToken": token,
          "Offers": [
            REQUESTED_SCOPE
          ],
          "Query": {
            "code_challenge": challenge,
            "code_challenge_method": "S256",
            "state": generate_oauth_challenge(),
            "prompt": "select_account"
          },
          "RedirectUri": redirect_uri_value,
          "Sandbox": "RETAIL",
          "TokenType": "code",
          "TitleId": "1794566092",
        }),
        key,
        MinecraftAuthStep::SisuAuthenticate,
        current_date,
    )
    .await?;

    let session_id = res
        .headers
        .get("X-SessionId")
        .and_then(|x| x.to_str().ok())
        .ok_or_else(|| MinecraftAuthenticationError::NoSessionId)?
        .to_string();

    Ok((
        session_id,
        RequestWithDate {
            date: res.current_date,
            value: res.body,
        },
    ))
}

#[derive(Deserialize)]
struct OAuthToken {
    // pub token_type: String,
    pub expires_in: u64,
    // pub scope: String,
    pub access_token: String,
    pub refresh_token: String,
    // pub user_id: String,
    // pub foci: String,
}

async fn oauth_token(code: &str, verifier: &str) -> Result<RequestWithDate<OAuthToken>> {
    let mut query = HashMap::new();
    query.insert("client_id", "00000000402b5328");
    query.insert("code", code);
    query.insert("code_verifier", verifier);
    query.insert("grant_type", "authorization_code");
    query.insert("redirect_uri", AUTH_REPLY_URL);
    query.insert("scope", REQUESTED_SCOPE);

    let res = auth_retry(|| {
        HTTP_CLIENT
            .post("https://login.live.com/oauth20_token.srf")
            .header("Accept", "application/json")
            .timeout(AUTH_REQUEST_TIMEOUT)
            .form(&query)
            .send()
    })
    .await
    .map_err(|source| MinecraftAuthenticationError::Request {
        source,
        step: MinecraftAuthStep::GetOAuthToken,
    })?;

    let status = res.status();
    let current_date = get_date_header(res.headers());
    let text = res
        .text()
        .await
        .map_err(|source| MinecraftAuthenticationError::Request {
            source,
            step: MinecraftAuthStep::GetOAuthToken,
        })?;

    let body = serde_json::from_str(&text).map_err(|source| {
        MinecraftAuthenticationError::DeserializeResponse {
            source,
            raw: text,
            step: MinecraftAuthStep::GetOAuthToken,
            status_code: status,
        }
    })?;

    Ok(RequestWithDate {
        date: current_date,
        value: body,
    })
}

/// Direct OAuth2 token exchange (for localhost redirect)
async fn direct_oauth_token(
    code: &str,
    verifier: &str,
    redirect_uri: &str,
) -> Result<RequestWithDate<OAuthToken>> {
    let mut query = HashMap::new();
    query.insert("client_id", DIRECT_OAUTH_CLIENT_ID);
    query.insert("code", code);
    query.insert("code_verifier", verifier);
    query.insert("grant_type", "authorization_code");
    query.insert("redirect_uri", redirect_uri);

    let res = auth_retry(|| {
        HTTP_CLIENT
            .post(DIRECT_OAUTH_TOKEN_URL)
            .header("Accept", "application/json")
            .timeout(AUTH_REQUEST_TIMEOUT)
            .form(&query)
            .send()
    })
    .await
    .map_err(|source| MinecraftAuthenticationError::Request {
        source,
        step: MinecraftAuthStep::GetOAuthToken,
    })?;

    let status = res.status();
    let current_date = get_date_header(res.headers());
    let text = res
        .text()
        .await
        .map_err(|source| MinecraftAuthenticationError::Request {
            source,
            step: MinecraftAuthStep::GetOAuthToken,
        })?;

    let body = serde_json::from_str(&text).map_err(|source| {
        MinecraftAuthenticationError::DeserializeResponse {
            source,
            raw: text,
            step: MinecraftAuthStep::GetOAuthToken,
            status_code: status,
        }
    })?;

    Ok(RequestWithDate {
        date: current_date,
        value: body,
    })
}

/// Xbox authentication using RPS method (direct, no SISU)
async fn xbox_authenticate_rps(access_token: &str) -> Result<String> {
    let res = auth_retry(|| {
        HTTP_CLIENT
            .post("https://user.auth.xboxlive.com/user/authenticate")
            .header("Content-Type", "application/json")
            .header("Accept", "application/json")
            .timeout(AUTH_REQUEST_TIMEOUT)
            .json(&json!({
                "Properties": {
                    "AuthMethod": "RPS",
                    "SiteName": "user.auth.xboxlive.com",
                    "RpsTicket": format!("d={}", access_token)
                },
                "RelyingParty": "http://auth.xboxlive.com",
                "TokenType": "JWT"
            }))
            .send()
    })
    .await
    .map_err(|source| MinecraftAuthenticationError::Request {
        source,
        step: MinecraftAuthStep::SisuAuthorize,
    })?;

    let status = res.status();
    let text = res
        .text()
        .await
        .map_err(|source| MinecraftAuthenticationError::Request {
            source,
            step: MinecraftAuthStep::SisuAuthorize,
        })?;

    let json: serde_json::Value = serde_json::from_str(&text).map_err(|source| {
        MinecraftAuthenticationError::DeserializeResponse {
            source,
            raw: text.clone(),
            step: MinecraftAuthStep::SisuAuthorize,
            status_code: status,
        }
    })?;

    json.get("Token")
        .and_then(|t| t.as_str())
        .map(|s| s.to_string())
        .ok_or_else(|| {
            AppError::MinecraftAuthenticationError(
                MinecraftAuthenticationError::DeserializeResponse {
                    source: serde_json::Error::io(std::io::Error::new(
                        std::io::ErrorKind::InvalidData,
                        "Missing Token field in Xbox authentication response",
                    )),
                    raw: text,
                    step: MinecraftAuthStep::SisuAuthorize,
                    status_code: status,
                }
            )
        })
}

/// XSTS authorization (direct, no device token)
/// Xbox error response structure for XSTS authorization failures
#[derive(Deserialize, Debug)]
#[allow(non_snake_case)]
struct XboxErrorResponse {
    XErr: Option<u64>,
    Message: Option<String>,
    Redirect: Option<String>,
}

/// Converts Xbox error codes to user-friendly messages
fn xbox_error_to_message(xerr: u64, redirect: Option<&str>) -> String {
    match xerr {
        2148916233 => "This Microsoft account doesn't have an Xbox account. Please create one at xbox.com or sign in to the Xbox app first.".to_string(),
        2148916235 => "This is a child account that needs parental approval. Please have a parent approve Xbox Live access.".to_string(),
        2148916236 | 2148916237 => "Xbox Live is not available in your country/region or adult verification is required.".to_string(),
        2148916238 => "This is a child account. Child accounts cannot access Minecraft without parental setup.".to_string(),
        _ => format!(
            "Xbox authentication failed (Error code: {}). {}",
            xerr,
            redirect.map(|r| format!("Please visit: {}", r)).unwrap_or_default()
        ),
    }
}

async fn xsts_authorize_direct(xbox_token: String) -> Result<DeviceToken> {
    let res = auth_retry(|| {
        HTTP_CLIENT
            .post("https://xsts.auth.xboxlive.com/xsts/authorize")
            .header("Content-Type", "application/json")
            .header("Accept", "application/json")
            .timeout(AUTH_REQUEST_TIMEOUT)
            .json(&json!({
                "Properties": {
                    "SandboxId": "RETAIL",
                    "UserTokens": [xbox_token]
                },
                "RelyingParty": "rp://api.minecraftservices.com/",
                "TokenType": "JWT"
            }))
            .send()
    })
    .await
    .map_err(|source| MinecraftAuthenticationError::Request {
        source,
        step: MinecraftAuthStep::XstsAuthorize,
    })?;

    let status = res.status();
    let _current_date = get_date_header(res.headers());
    let text = res
        .text()
        .await
        .map_err(|source| MinecraftAuthenticationError::Request {
            source,
            step: MinecraftAuthStep::XstsAuthorize,
        })?;

    // Check for Xbox error response (401 Unauthorized with XErr code)
    if status == reqwest::StatusCode::UNAUTHORIZED {
        if let Ok(xbox_error) = serde_json::from_str::<XboxErrorResponse>(&text) {
            if let Some(xerr) = xbox_error.XErr {
                let message = xbox_error_to_message(xerr, xbox_error.Redirect.as_deref());
                info!("Xbox authentication error: XErr={}, Message={:?}", xerr, xbox_error.Message);
                return Err(MinecraftAuthenticationError::XboxError(message).into());
            }
        }
    }

    let body: DeviceToken = serde_json::from_str(&text).map_err(|source| {
        MinecraftAuthenticationError::DeserializeResponse {
            source,
            raw: text,
            step: MinecraftAuthStep::XstsAuthorize,
            status_code: status,
        }
    })?;

    Ok(body)
}

async fn oauth_refresh(refresh_token: &str) -> Result<RequestWithDate<OAuthToken>> {
    let mut query = HashMap::new();
    query.insert("client_id", "00000000402b5328");
    query.insert("refresh_token", refresh_token);
    query.insert("grant_type", "refresh_token");
    query.insert("redirect_uri", AUTH_REPLY_URL);
    query.insert("scope", REQUESTED_SCOPE);

    let res = auth_retry(|| {
        HTTP_CLIENT
            .post("https://login.live.com/oauth20_token.srf")
            .header("Accept", "application/json")
            .timeout(AUTH_REQUEST_TIMEOUT)
            .form(&query)
            .send()
    })
    .await
    .map_err(|source| MinecraftAuthenticationError::Request {
        source,
        step: MinecraftAuthStep::RefreshOAuthToken,
    })?;

    let status = res.status();
    let current_date = get_date_header(res.headers());
    let text = res
        .text()
        .await
        .map_err(|source| MinecraftAuthenticationError::Request {
            source,
            step: MinecraftAuthStep::RefreshOAuthToken,
        })?;

    let body = serde_json::from_str(&text).map_err(|source| {
        MinecraftAuthenticationError::DeserializeResponse {
            source,
            raw: text,
            step: MinecraftAuthStep::RefreshOAuthToken,
            status_code: status,
        }
    })?;

    Ok(RequestWithDate {
        date: current_date,
        value: body,
    })
}

/// Refresh OAuth token for accounts created with browser-based login (Direct OAuth flow)
/// Uses the same client_id and token URL as the browser login
async fn oauth_refresh_direct(refresh_token: &str) -> Result<RequestWithDate<OAuthToken>> {
    let mut query = HashMap::new();
    query.insert("client_id", DIRECT_OAUTH_CLIENT_ID);
    query.insert("refresh_token", refresh_token);
    query.insert("grant_type", "refresh_token");
    query.insert("scope", "XboxLive.signin offline_access");

    let res = auth_retry(|| {
        HTTP_CLIENT
            .post(DIRECT_OAUTH_TOKEN_URL)
            .header("Accept", "application/json")
            .timeout(AUTH_REQUEST_TIMEOUT)
            .form(&query)
            .send()
    })
    .await
    .map_err(|source| MinecraftAuthenticationError::Request {
        source,
        step: MinecraftAuthStep::RefreshOAuthToken,
    })?;

    let status = res.status();
    let current_date = get_date_header(res.headers());
    let text = res
        .text()
        .await
        .map_err(|source| MinecraftAuthenticationError::Request {
            source,
            step: MinecraftAuthStep::RefreshOAuthToken,
        })?;

    let body = serde_json::from_str(&text).map_err(|source| {
        MinecraftAuthenticationError::DeserializeResponse {
            source,
            raw: text,
            step: MinecraftAuthStep::RefreshOAuthToken,
            status_code: status,
        }
    })?;

    Ok(RequestWithDate {
        date: current_date,
        value: body,
    })
}

#[derive(Deserialize, Debug)]
#[serde(rename_all = "PascalCase")]
struct SisuAuthorize {
    // pub authorization_token: DeviceToken,
    // pub device_token: String,
    // pub sandbox: String,
    pub title_token: DeviceToken,
    pub user_token: DeviceToken,
    // pub web_page: String,
}

async fn sisu_authorize(
    session_id: Option<&str>,
    access_token: &str,
    device_token: &str,
    key: &DeviceTokenKey,
    current_date: DateTime<Utc>,
) -> Result<RequestWithDate<SisuAuthorize>> {
    let res = send_signed_request(
        None,
        "https://sisu.xboxlive.com/authorize",
        "/authorize",
        json!({
            "AccessToken": format!("t={access_token}"),
            "AppId": "00000000402b5328",
            "DeviceToken": device_token,
            "ProofKey": {
                "kty": "EC",
                "x": key.x,
                "y": key.y,
                "crv": "P-256",
                "alg": "ES256",
                "use": "sig"
            },
            "Sandbox": "RETAIL",
            "SessionId": session_id,
            "SiteName": "user.auth.xboxlive.com",
            "RelyingParty": "http://xboxlive.com",
            "UseModernGamertag": true
        }),
        key,
        MinecraftAuthStep::SisuAuthorize,
        current_date,
    )
    .await?;

    Ok(RequestWithDate {
        date: res.current_date,
        value: res.body,
    })
}

async fn xsts_authorize(
    authorize: SisuAuthorize,
    device_token: &str,
    key: &DeviceTokenKey,
    current_date: DateTime<Utc>,
) -> Result<RequestWithDate<DeviceToken>> {
    let res = send_signed_request(
        None,
        "https://xsts.auth.xboxlive.com/xsts/authorize",
        "/xsts/authorize",
        json!({
            "RelyingParty": "rp://api.minecraftservices.com/",
            "TokenType": "JWT",
            "Properties": {
                "SandboxId": "RETAIL",
                "UserTokens": [authorize.user_token.token],
                "DeviceToken": device_token,
                "TitleToken": authorize.title_token.token,
            },
        }),
        key,
        MinecraftAuthStep::XstsAuthorize,
        current_date,
    )
    .await?;

    Ok(RequestWithDate {
        date: res.current_date,
        value: res.body,
    })
}

#[derive(Deserialize)]
struct MinecraftToken {
    // pub username: String,
    pub access_token: String,
    // pub token_type: String,
    /// Lifetime of the Minecraft access token in seconds (~86400). Tracked so the refresh
    /// guard keys on the *Minecraft* token rather than the Microsoft OAuth token.
    #[serde(default)]
    pub expires_in: u64,
}

/// Absolute expiry for a freshly minted Minecraft access token. Mirrors Prism's
/// `currentTime + expires_in`, with a defensive 24h fallback when the field is absent (0).
pub(crate) fn mc_token_expiry(expires_in: u64) -> DateTime<Utc> {
    let secs = if expires_in == 0 { 24 * 3600 } else { expires_in as i64 };
    Utc::now() + Duration::seconds(secs)
}

async fn minecraft_token(
    token: DeviceToken,
) -> std::result::Result<MinecraftToken, MinecraftAuthenticationError> {
    let uhs = token
        .display_claims
        .get("xui")
        .and_then(|x| x.get(0))
        .and_then(|x| x.get("uhs"))
        .and_then(|x| x.as_str().map(String::from))
        .ok_or_else(|| MinecraftAuthenticationError::NoUserHash)?;

    let token = token.token;

    let res = auth_retry(|| {
        HTTP_CLIENT
            .post("https://api.minecraftservices.com/launcher/login")
            .header("Accept", "application/json")
            .timeout(AUTH_REQUEST_TIMEOUT)
            .json(&json!({
                "platform": "PC_LAUNCHER",
                "xtoken": format!("XBL3.0 x={uhs};{token}"),
            }))
            .send()
    })
    .await
    .map_err(|source| MinecraftAuthenticationError::Request {
        source,
        step: MinecraftAuthStep::MinecraftToken,
    })?;

    let status = res.status();
    let text = res
        .text()
        .await
        .map_err(|source| MinecraftAuthenticationError::Request {
            source,
            step: MinecraftAuthStep::MinecraftToken,
        })?;

    serde_json::from_str(&text).map_err(|source| {
        MinecraftAuthenticationError::DeserializeResponse {
            source,
            raw: text,
            step: MinecraftAuthStep::MinecraftToken,
            status_code: status,
        }
    })
}

#[derive(Deserialize, Debug)]
pub struct MinecraftProfile {
    pub id: Uuid,
    pub name: String,
}

async fn minecraft_profile(
    token: &str,
) -> std::result::Result<MinecraftProfile, MinecraftAuthenticationError> {
    let res = auth_retry(|| {
        HTTP_CLIENT
            .get("https://api.minecraftservices.com/minecraft/profile")
            .header("Accept", "application/json")
            .timeout(AUTH_REQUEST_TIMEOUT)
            .bearer_auth(token)
            .send()
    })
    .await
    .map_err(|source| MinecraftAuthenticationError::Request {
        source,
        step: MinecraftAuthStep::MinecraftProfile,
    })?;

    read_profile_response(res).await
}

async fn create_minecraft_profile(
    token: &str,
    username: &str,
) -> std::result::Result<MinecraftProfile, MinecraftAuthenticationError> {
    let res = HTTP_CLIENT
        .post("https://api.minecraftservices.com/minecraft/profile")
        .header("Accept", "application/json")
        .timeout(AUTH_REQUEST_TIMEOUT)
        .bearer_auth(token)
        .json(&json!({ "profileName": username }))
        .send()
        .await
        .map_err(|source| MinecraftAuthenticationError::Request {
            source,
            step: MinecraftAuthStep::MinecraftProfile,
        })?;

    read_profile_response(res).await
}

async fn read_profile_response(
    res: Response,
) -> std::result::Result<MinecraftProfile, MinecraftAuthenticationError> {
    let status = res.status();
    let text = res
        .text()
        .await
        .map_err(|source| MinecraftAuthenticationError::Request {
            source,
            step: MinecraftAuthStep::MinecraftProfile,
        })?;
    parse_profile_response(status, text)
}

pub fn parse_profile_response(
    status: reqwest::StatusCode,
    text: String,
) -> std::result::Result<MinecraftProfile, MinecraftAuthenticationError> {
    if status == reqwest::StatusCode::NOT_FOUND {
        return Err(MinecraftAuthenticationError::NoMinecraftProfile);
    }
    parse_auth_response(status, text, MinecraftAuthStep::MinecraftProfile)
}

fn parse_auth_response<T: DeserializeOwned>(
    status: reqwest::StatusCode,
    text: String,
    step: MinecraftAuthStep,
) -> std::result::Result<T, MinecraftAuthenticationError> {
    serde_json::from_str(&text).map_err(|source| MinecraftAuthenticationError::DeserializeResponse {
        source,
        raw: text,
        step,
        status_code: status,
    })
}

#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum UsernameAvailability {
    Available,
    Duplicate,
    NotAllowed,
}

pub fn is_valid_username(username: &str) -> bool {
    (3..=16).contains(&username.len())
        && username.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

fn require_valid_username(username: &str) -> Result<()> {
    if is_valid_username(username) {
        Ok(())
    } else {
        Err(AppError::InvalidInput("Not a valid Minecraft username".to_string()))
    }
}

async fn username_availability(
    token: &str,
    username: &str,
) -> std::result::Result<UsernameAvailability, MinecraftAuthenticationError> {
    let request_error = |source| MinecraftAuthenticationError::Request {
        source,
        step: MinecraftAuthStep::UsernameAvailability,
    };
    let res = HTTP_CLIENT
        .get(format!(
            "https://api.minecraftservices.com/minecraft/profile/name/{username}/available"
        ))
        .header("Accept", "application/json")
        .timeout(AUTH_REQUEST_TIMEOUT)
        .bearer_auth(token)
        .send()
        .await
        .map_err(request_error)?;
    let status = res.status();
    let text = res.text().await.map_err(request_error)?;
    parse_availability_response(status, text)
}

pub fn parse_availability_response(
    status: reqwest::StatusCode,
    text: String,
) -> std::result::Result<UsernameAvailability, MinecraftAuthenticationError> {
    #[derive(Deserialize)]
    struct Availability {
        status: UsernameAvailability,
    }

    parse_auth_response::<Availability>(status, text, MinecraftAuthStep::UsernameAvailability)
        .map(|body| body.status)
}

#[derive(Deserialize, Debug)]
#[serde(rename_all = "camelCase")]
struct MinecraftEntitlements {
    #[serde(default)]
    items: Vec<EntitlementItem>,
}

#[derive(Deserialize, Debug)]
struct EntitlementItem {
    name: String,
}

async fn minecraft_entitlements(
    token: &str,
) -> std::result::Result<MinecraftEntitlements, MinecraftAuthenticationError> {
    let res = auth_retry(|| {
        HTTP_CLIENT
            .get(format!(
                "https://api.minecraftservices.com/entitlements/license?requestId={}",
                Uuid::new_v4()
            ))
            .header("Accept", "application/json")
            .timeout(AUTH_REQUEST_TIMEOUT)
            .bearer_auth(token)
            .send()
    })
    .await
    .map_err(|source| MinecraftAuthenticationError::Request {
        source,
        step: MinecraftAuthStep::MinecraftEntitlements,
    })?;

    let status = res.status();
    let text = res
        .text()
        .await
        .map_err(|source| MinecraftAuthenticationError::Request {
            source,
            step: MinecraftAuthStep::MinecraftEntitlements,
        })?;

    let entitlements: MinecraftEntitlements = serde_json::from_str(&text).map_err(|source| {
        MinecraftAuthenticationError::DeserializeResponse {
            source,
            raw: text,
            step: MinecraftAuthStep::MinecraftEntitlements,
            status_code: status,
        }
    })?;

    // Check if the account has a Minecraft Java Edition license
    // Valid license items are "product_minecraft" or "game_minecraft"
    let has_java_license = entitlements.items.iter().any(|item| {
        item.name == "product_minecraft" || item.name == "game_minecraft"
    });

    if !has_java_license {
        info!("No Minecraft Java license found. Entitlements: {:?}", entitlements.items);
        return Err(MinecraftAuthenticationError::NoMinecraftLicense);
    }

    Ok(entitlements)
}

pub fn keep_cached_credentials_reason(err: &AppError) -> Option<&'static str> {
    match err {
        AppError::MinecraftAuthenticationError(MinecraftAuthenticationError::Request {
            source,
            ..
        }) => {
            if source.is_connect() {
                Some("Connection error")
            } else if source.is_timeout() {
                Some("Timeout")
            } else {
                None
            }
        }
        AppError::MinecraftAuthenticationError(
            MinecraftAuthenticationError::DeserializeResponse { status_code, .. },
        ) => {
            if status_code.as_u16() == 429 || status_code.is_server_error() {
                Some("Transient outage")
            } else if status_code.is_success() {
                Some("Unparseable response on a success status")
            } else {
                None
            }
        }
        _ => None,
    }
}

pub fn credentials_unavailable_error(err: &AppError) -> AppError {
    let service_unreachable = keep_cached_credentials_reason(err).is_some()
        || matches!(
            err,
            AppError::MinecraftAuthenticationError(MinecraftAuthenticationError::Request { .. })
        );
    if service_unreachable {
        AppError::AuthServiceUnavailable
    } else {
        AppError::NoCredentialsError
    }
}

pub fn is_offline_error(err: &AppError) -> bool {
    matches!(
        err,
        AppError::MinecraftAuthenticationError(MinecraftAuthenticationError::Request {
            source,
            ..
        }) if source.is_connect() || source.is_timeout()
    )
}

async fn emit_offline_mode(username: &str) {
    let Ok(state) = State::get().await else {
        return;
    };
    let payload = EventPayload {
        event_id: uuid::Uuid::new_v4(),
        event_type: EventType::OfflineMode,
        target_id: None,
        message: String::from(username),
        progress: None,
        error: None,
    };
    if let Err(e) = state.emit_event(payload).await {
        error!("[Token Check] Failed to emit offline-mode event: {}", e);
    }
}

// auth utils
async fn auth_retry<F>(
    reqwest_request: impl Fn() -> F,
) -> std::result::Result<reqwest::Response, reqwest::Error>
where
    F: Future<Output = std::result::Result<Response, reqwest::Error>>,
{
    const RETRY_COUNT: usize = 5; // Does command 9 times
    const RETRY_WAIT: std::time::Duration = std::time::Duration::from_millis(250);
    const RETRY_BUDGET: std::time::Duration = std::time::Duration::from_secs(15);

    let start = std::time::Instant::now();
    let mut resp = reqwest_request().await;
    for i in 0..RETRY_COUNT {
        match &resp {
            Ok(_) => {
                break;
            }
            Err(err) => {
                if !(err.is_connect() || err.is_timeout()) {
                    break;
                }
                if i >= RETRY_COUNT - 1 {
                    break;
                }
                if start.elapsed() >= RETRY_BUDGET {
                    info!(
                        "Request still failing after {:?} of retries; treating as unreachable.",
                        start.elapsed()
                    );
                    break;
                }
                info!("Request failed with connect error, retrying...",);
                tokio::time::sleep(RETRY_WAIT).await;
                resp = reqwest_request().await;
            }
        }
    }

    resp
}

pub struct DeviceTokenKey {
    pub id: String,
    pub key: SigningKey,
    pub x: String,
    pub y: String,
}

fn generate_key() -> Result<DeviceTokenKey> {
    let id = Uuid::new_v4().to_string().to_uppercase();

    let signing_key = SigningKey::random(&mut OsRng);
    let public_key = VerifyingKey::from(&signing_key);

    let encoded_point = public_key.to_encoded_point(false);

    Ok(DeviceTokenKey {
        id,
        key: signing_key,
        x: BASE64_URL_SAFE_NO_PAD.encode(
            encoded_point
                .x()
                .ok_or_else(|| MinecraftAuthenticationError::ReadingPublicKey)?,
        ),
        y: BASE64_URL_SAFE_NO_PAD.encode(
            encoded_point
                .y()
                .ok_or_else(|| MinecraftAuthenticationError::ReadingPublicKey)?,
        ),
    })
}

struct SignedRequestResponse<T> {
    pub headers: HeaderMap,
    pub current_date: DateTime<Utc>,
    pub body: T,
}

async fn send_signed_request<T: DeserializeOwned>(
    authorization: Option<&str>,
    url: &str,
    url_path: &str,
    raw_body: serde_json::Value,
    key: &DeviceTokenKey,
    step: MinecraftAuthStep,
    current_date: DateTime<Utc>,
) -> Result<SignedRequestResponse<T>> {
    let auth = authorization.map_or(Vec::new(), |v| v.as_bytes().to_vec());

    let body = serde_json::to_vec(&raw_body)
        .map_err(|source| MinecraftAuthenticationError::SerializeBody { source, step })?;
    let time: u128 = { ((current_date.timestamp() as u128) + 11644473600) * 10000000 };

    let mut buffer = Vec::new();
    buffer.extend_from_slice(&1_u32.to_be_bytes()[..]);
    buffer.push(0_u8);
    buffer.extend_from_slice(&(time as u64).to_be_bytes()[..]);
    buffer.push(0_u8);
    buffer.extend_from_slice("POST".as_bytes());
    buffer.push(0_u8);
    buffer.extend_from_slice(url_path.as_bytes());
    buffer.push(0_u8);
    buffer.extend_from_slice(&auth);
    buffer.push(0_u8);
    buffer.extend_from_slice(&body);
    buffer.push(0_u8);

    let ecdsa_sig: Signature = key.key.sign(&buffer);

    let mut sig_buffer = Vec::new();
    sig_buffer.extend_from_slice(&1_i32.to_be_bytes()[..]);
    sig_buffer.extend_from_slice(&(time as u64).to_be_bytes()[..]);
    sig_buffer.extend_from_slice(&ecdsa_sig.r().to_bytes());
    sig_buffer.extend_from_slice(&ecdsa_sig.s().to_bytes());

    let signature = BASE64_STANDARD.encode(&sig_buffer);

    let res = auth_retry(|| {
        let mut request = HTTP_CLIENT
            .post(url)
            .header("Content-Type", "application/json; charset=utf-8")
            .header("Accept", "application/json")
            .header("Signature", &signature)
            .timeout(AUTH_REQUEST_TIMEOUT);

        if url != "https://sisu.xboxlive.com/authorize" {
            request = request.header("x-xbl-contract-version", "1");
        }

        if let Some(auth) = authorization {
            request = request.header("Authorization", auth);
        }

        request.body(body.clone()).send()
    })
    .await
    .map_err(|source| MinecraftAuthenticationError::Request { source, step })?;

    let status = res.status();
    let headers = res.headers().clone();

    let current_date = get_date_header(&headers);

    let text = res
        .text()
        .await
        .map_err(|source| MinecraftAuthenticationError::Request { source, step })?;

    // Handle empty response body from Microsoft (status 400 with empty body)
    if text.trim().is_empty() {
        return Err(AppError::MinecraftAuthenticationError(MinecraftAuthenticationError::DeserializeResponse {
            source: serde_json::Error::io(std::io::Error::new(std::io::ErrorKind::UnexpectedEof, "Empty response body")),
            raw: text,
            step,
            status_code: status,
        }));
    }

    // Check for Xbox error response (401 Unauthorized with XErr code)
    if status == reqwest::StatusCode::UNAUTHORIZED {
        if let Ok(xbox_error) = serde_json::from_str::<XboxErrorResponse>(&text) {
            if let Some(xerr) = xbox_error.XErr {
                let message = xbox_error_to_message(xerr, xbox_error.Redirect.as_deref());
                info!("Xbox authentication error in signed request: XErr={}, Message={:?}", xerr, xbox_error.Message);
                return Err(AppError::MinecraftAuthenticationError(MinecraftAuthenticationError::XboxError(message)));
            }
        }
    }

    let body = serde_json::from_str(&text).map_err(|source| {
        MinecraftAuthenticationError::DeserializeResponse {
            source,
            raw: text,
            step,
            status_code: status,
        }
    })?;
    Ok(SignedRequestResponse {
        headers,
        current_date,
        body,
    })
}

fn get_date_header(headers: &HeaderMap) -> DateTime<Utc> {
    headers
        .get(reqwest::header::DATE)
        .and_then(|x| x.to_str().ok())
        .and_then(|x| DateTime::parse_from_rfc2822(x).ok())
        .map_or(Utc::now(), |x| x.with_timezone(&Utc))
}

fn generate_oauth_challenge() -> String {
    let mut rng = rand::thread_rng();

    let bytes: Vec<u8> = (0..64).map(|_| rng.gen::<u8>()).collect();
    bytes.iter().map(|byte| format!("{:02x}", byte)).collect()
}

/// Starts a local HTTP server to listen for OAuth callback.
/// Returns a oneshot receiver that will receive the authorization code when the callback is received.
/// 
/// # Arguments
/// * `port` - The port to listen on
/// * `success_html` - HTML content to display on successful authentication
/// * `error_html` - HTML content to display on authentication error
pub async fn start_oauth_callback_server(
    port: u16,
    success_html: String,
    error_html: String,
) -> Result<(tokio::task::JoinHandle<Result<()>>, oneshot::Receiver<Result<String>>)> {
    info!("[OAuth Server] Starting callback server on port {}", port);

    let (tx, rx) = oneshot::channel();
    let tx_shared = Arc::new(tokio::sync::Mutex::new(Some(tx)));
    let success_html_shared = Arc::new(success_html);
    let error_html_shared = Arc::new(error_html);

    // Create the router with shared state
    let app = Router::new().route(
        "/callback",
        get({
            let tx_shared = tx_shared.clone();
            let success_html_shared = success_html_shared.clone();
            let error_html_shared = error_html_shared.clone();
            move |Query(params): Query<HashMap<String, String>>| {
                let tx_shared = tx_shared.clone();
                let success_html_shared = success_html_shared.clone();
                let error_html_shared = error_html_shared.clone();
                async move {
                    if let Some(code) = params.get("code") {
                        info!("[OAuth Server] Received authorization code");
                        // Send the code through the channel
                        if let Some(tx) = tx_shared.lock().await.take() {
                            let _ = tx.send(Ok(code.clone()));
                        }
                        Html(success_html_shared.as_str().to_string())
                    } else if let Some(error) = params.get("error") {
                        let error_description = params
                            .get("error_description")
                            .map(|s| s.as_str())
                            .unwrap_or("Unknown error");
                        error!(
                            "[OAuth Server] Received error: {} - {}",
                            error, error_description
                        );
                        // Send error through the channel
                        if let Some(tx) = tx_shared.lock().await.take() {
                            let _ = tx.send(Err(AppError::AccountError(format!(
                                "OAuth error: {} - {}",
                                error, error_description
                            ))));
                        }
                        // Inject error into HTML template via URL parameters
                        // The JavaScript in the template will handle displaying the error
                        let _error_url = format!("?error={}&error_description={}", 
                            urlencoding::encode(error),
                            urlencoding::encode(error_description));
                        Html(error_html_shared.as_str().to_string())
                    } else {
                        error!("[OAuth Server] Received callback without code or error");
                        // Send error through the channel
                        if let Some(tx) = tx_shared.lock().await.take() {
                            let _ = tx.send(Err(AppError::AccountError(
                                "No authorization code received".to_string(),
                            )));
                        }
                        // Use error HTML template (error will be handled by JavaScript in the template)
                        Html(error_html_shared.as_str().to_string())
                    }
                }
            }
        }),
    );

    // Bind to the address
    let addr = format!("127.0.0.1:{}", port);
    let listener = TcpListener::bind(&addr)
        .await
        .map_err(|e| AppError::Other(format!("Failed to bind to {}: {}", addr, e)))?;

    info!("[OAuth Server] Listening on http://{}", addr);

    // Spawn the server task using axum's serve
    let handle = tokio::spawn(async move {
        axum::serve(listener, app)
            .await
            .map_err(|e| AppError::Other(format!("Server error: {}", e)))?;
        Ok(())
    });

    Ok((handle, rx))
}

#[cfg(mobile)]
async fn mobile_install_id() -> Result<String> {
    let path = LAUNCHER_DIRECTORY.root_dir().join("install_id");
    if let Ok(id) = tokio::fs::read_to_string(&path).await {
        return Ok(id.trim().to_string());
    }
    let id = Uuid::new_v4().to_string();
    tokio::fs::create_dir_all(LAUNCHER_DIRECTORY.root_dir()).await?;
    tokio::fs::write(&path, &id).await?;
    Ok(id)
}
