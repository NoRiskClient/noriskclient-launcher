use crate::minecraft::minecraft_auth::{MinecraftAuthStep, MinecraftAuthenticationError};
use fastnbt::error::Error as FastNbtError;
use fs_extra::error::Error as FsExtraError;
use reqwest::StatusCode;
use serde::Serialize;
use std::io;
use thiserror::Error;
use uuid::Uuid;

#[derive(Error, Debug)]
pub enum AppError {
    #[error("Minecraft API error: {0}")]
    MinecraftApi(#[from] reqwest::Error),

    #[error("IO error: {0}")]
    Io(#[from] io::Error),

    #[error("Could not access {}: {source}", .path.display())]
    FileAccess {
        path: std::path::PathBuf,
        source: io::Error,
    },

    #[error("The main window could not be created: {0}")]
    MainWindow(tauri::Error),

    #[error("Download error: {0}")]
    Download(String),

    #[error("Could not reach {host}: {reason}")]
    ServerUnreachable { host: String, reason: String },

    #[error("Files from the NoRisk pack are missing: {} ({reason})", .mods.join(", "))]
    PackFilesMissing { mods: Vec<String>, reason: String },

    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),

    #[error("Task error: {0}")]
    Task(#[from] tokio::task::JoinError),

    #[error("Zip error: {0}")]
    Zip(#[from] zip::result::ZipError),

    #[error("Java download error: {0}")]
    JavaDownload(String),

    #[error("Version not found: {0}")]
    VersionNotFound(String),

    #[error("Fabric error: {0}")]
    FabricError(String),

    #[error("Quilt error: {0}")]
    QuiltError(String),

    #[error("Unknown error: {0}")]
    Unknown(String),

    #[error("Library not found: {0}")]
    LibraryNotFound(String),

    #[error("Forge error: {0}")]
    ForgeError(String),

    #[error("NeoForge error: {0}")]
    NeoForgeError(String),

    #[error("Semaphore acquire error: {0}")]
    Semaphore(#[from] tokio::sync::AcquireError),

    #[error("Profile not found: {0}")]
    ProfileNotFound(Uuid),

    #[error("Mod with ID '{mod_id}' not found in profile '{profile_id}'")]
    ModNotFoundInProfile { profile_id: Uuid, mod_id: Uuid },

    #[error("File is in use by another program: {}", .0.display())]
    FileInUse(std::path::PathBuf),

    #[error("{0} only offers its source code in this version. Minecraft cannot start with it, choose another version.")]
    SourcesJar(String),

    #[error("Other error: {0}")]
    Other(String),

    #[error("This file is not a modpack")]
    NotAModpack,

    #[error("This modpack file is damaged or incomplete")]
    DamagedModpack,

    #[error("The clip engine is not running")]
    ClipEngineOff,

    #[error("Database error: {0}")]
    Database(#[from] sqlx::Error),

    #[error("{0}")]
    DatabaseUnavailable(String),

    #[error("Tauri error: {0}")]
    TauriError(#[from] tauri::Error),

    #[error("Account error: {0}")]
    AccountError(String),

    #[error("Discord error: {0}")]
    DiscordError(String),

    #[error("Minecraft authentication error: {0}")]
    MinecraftAuthenticationError(#[from] MinecraftAuthenticationError),

    #[error("User is not logged in, no credentials available!")]
    NoCredentialsError,

    #[error("The sign-in service is temporarily unreachable, please try again shortly")]
    AuthServiceUnavailable,

    #[error("Process spawn failed: {0}")]
    ProcessSpawnFailed(String),

    #[error("Process not found: {0}")]
    ProcessNotFound(Uuid),

    #[error("Process kill failed: {0}")]
    ProcessKillFailed(u32),

    #[error("Request error: {0}")]
    RequestError(String),

    #[error("API error [{status}]: {translatable_key}")]
    ApiError {
        status: u16,
        translatable_key: String,
        args: Vec<String>,
    },

    #[error("HTTP {status}: {message}")]
    HttpStatus { status: u16, message: String },

    #[error("Parse error: {0}")]
    ParseError(String),

    #[error("Invalid Input: {0}")]
    InvalidInput(String),

    #[error("File not found: {0:?}")]
    FileNotFound(std::path::PathBuf),

    #[error("NBT parsing error: {0}")]
    Nbt(#[from] FastNbtError),

    #[error("Archive read error: {0}")]
    ArchiveReadError(String),

    #[error("PNG not found in archive: {0:?}")]
    PngNotFoundInArchive(std::path::PathBuf),

    // --- World Copy Errors ---
    #[error("World '{world_folder}' not found in profile {profile_id}.")]
    WorldNotFound {
        profile_id: Uuid,
        world_folder: String,
    },
    #[error("World '{world_folder}' already exists in profile {profile_id}.")]
    WorldAlreadyExists {
        profile_id: Uuid,
        world_folder: String,
    },
    #[error("World '{world_folder}' in profile {profile_id} is currently locked (in use).")]
    WorldLocked {
        profile_id: Uuid,
        world_folder: String,
    },
    #[error("Filesystem operation error (fs_extra): {0}")]
    FsExtra(#[from] FsExtraError),

    #[error("Resource not found: {0}")]
    NotFound(String),

    #[error("Invalid operation: {0}")]
    InvalidOperation(String),

    #[error("A skin must be a PNG image with 64x64 or 64x32 pixels")]
    InvalidSkinImage,

    #[error("Image processing error: {0}")]
    ImageProcessingError(String),

    #[error("Insufficient disk space on {path:?}. Required: {required_mb} MB, Available: {available_mb} MB, Shortfall: {shortfall_mb} MB")]
    InsufficientDiskSpace {
        path: std::path::PathBuf,
        required_mb: u64,
        available_mb: u64,
        shortfall_mb: u64,
    },
}

impl AppError {
    pub fn file_access(path: &std::path::Path) -> impl FnOnce(io::Error) -> Self + '_ {
        move |source| Self::FileAccess {
            path: path.to_path_buf(),
            source,
        }
    }

    pub fn from_request(url: &str, error: &reqwest::Error) -> Self {
        let reason = root_cause(error);
        if !error.is_connect() && !error.is_timeout() {
            return Self::Download(format!("HTTP request failed for {}: {}", url, reason));
        }
        let host = error.url().and_then(|url| url.host_str()).unwrap_or(url);
        Self::ServerUnreachable {
            host: host.to_string(),
            reason,
        }
    }

    pub fn wrap_unless_unreachable(self, wrap: impl FnOnce(Self) -> Self) -> Self {
        match self {
            Self::ServerUnreachable { .. } => self,
            other => wrap(other),
        }
    }

    pub fn unreachable_or(errors: Vec<Self>, fallback: Self) -> Self {
        errors
            .into_iter()
            .find(|error| matches!(error, Self::ServerUnreachable { .. }))
            .unwrap_or(fallback)
    }

    pub fn is_database_failure(&self) -> bool {
        matches!(self, Self::Database(_) | Self::DatabaseUnavailable(_))
    }
}

fn root_cause(error: &dyn std::error::Error) -> String {
    let mut cause = error;
    while let Some(source) = cause.source() {
        cause = source;
    }
    cause.to_string()
}

#[derive(Serialize, Debug, Default)]
pub struct CommandError {
    pub message: String,
    pub kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub translatable_key: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub args: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status: Option<u16>,
}

impl CommandError {
    pub fn event_message(self) -> String {
        match self.translatable_key {
            Some(key) => serde_json::json!({
                "translatableKey": key,
                "args": self.args.unwrap_or_default(),
            })
            .to_string(),
            None => self.message,
        }
    }
}

impl From<AppError> for CommandError {
    fn from(error: AppError) -> Self {
        match &error {
            AppError::ApiError {
                status,
                translatable_key,
                args,
            } => CommandError {
                message: error.to_string(),
                kind: "ApiError".to_string(),
                translatable_key: Some(translatable_key.clone()),
                args: Some(args.clone()),
                status: Some(*status),
            },
            AppError::ServerUnreachable { host, reason } => CommandError {
                message: error.to_string(),
                kind: "ServerUnreachable".to_string(),
                translatable_key: Some("errors.server_unreachable".to_string()),
                args: Some(vec![host.clone(), reason.clone()]),
                status: None,
            },
            AppError::PackFilesMissing { mods, reason } => CommandError {
                message: error.to_string(),
                kind: "PackFilesMissing".to_string(),
                translatable_key: Some("errors.pack_files_missing".to_string()),
                args: Some(vec![mods.join(", "), reason.clone()]),
                status: None,
            },
            AppError::FileInUse(path) => CommandError {
                message: error.to_string(),
                kind: "FileInUse".to_string(),
                translatable_key: Some("errors.file_in_use".to_string()),
                args: Some(vec![path.display().to_string()]),
                status: None,
            },
            AppError::SourcesJar(mod_name) => CommandError {
                message: error.to_string(),
                kind: "SourcesJar".to_string(),
                translatable_key: Some("errors.sources_jar".to_string()),
                args: Some(vec![mod_name.clone()]),
                status: None,
            },
            AppError::MinecraftAuthenticationError(MinecraftAuthenticationError::DeserializeResponse {
                step: MinecraftAuthStep::MinecraftToken,
                status_code: StatusCode::FORBIDDEN,
                ..
            }) => CommandError {
                message: error.to_string(),
                kind: "MinecraftSignInRefused".to_string(),
                translatable_key: Some("auth.errors.minecraft_refused".to_string()),
                args: None,
                status: Some(StatusCode::FORBIDDEN.as_u16()),
            },
            AppError::MinecraftAuthenticationError(MinecraftAuthenticationError::DeserializeResponse {
                step: MinecraftAuthStep::MinecraftToken,
                status_code: StatusCode::TOO_MANY_REQUESTS,
                ..
            }) => CommandError {
                message: error.to_string(),
                kind: "MinecraftSignInRateLimited".to_string(),
                translatable_key: Some("auth.errors.minecraft_rate_limited".to_string()),
                args: None,
                status: Some(StatusCode::TOO_MANY_REQUESTS.as_u16()),
            },
            AppError::InvalidSkinImage => CommandError {
                message: error.to_string(),
                kind: "InvalidSkinImage".to_string(),
                translatable_key: Some("skins.invalidImage".to_string()),
                args: None,
                status: None,
            },
            _ => CommandError {
                message: error.to_string(),
                kind: format!("{:?}", error),
                translatable_key: None,
                args: None,
                status: None,
            },
        }
    }
}

pub type Result<T> = std::result::Result<T, AppError>;
