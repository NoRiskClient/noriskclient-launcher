use std::ffi::{OsStr, OsString};
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

#[cfg(desktop)]
use crate::state::profile_state::ModSource;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SandboxMode {
    #[default]
    Never,
    Always,
    UnknownMods,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SandboxSettings {
    pub mode: SandboxMode,
    pub allow_network: bool,
    pub allow_downloads: bool,
    pub allow_documents: bool,
    pub extra_paths: Vec<String>,
}

impl Default for SandboxSettings {
    fn default() -> Self {
        Self {
            mode: SandboxMode::default(),
            allow_network: true,
            allow_downloads: true,
            allow_documents: false,
            extra_paths: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SandboxOverrides {
    pub mode: Option<SandboxMode>,
    pub allow_network: Option<bool>,
    pub allow_downloads: Option<bool>,
    pub allow_documents: Option<bool>,
    pub extra_paths: Option<Vec<String>>,
}

impl SandboxOverrides {
    pub fn is_unset(&self) -> bool {
        *self == Self::default()
    }

    pub fn apply(&self, defaults: &SandboxSettings) -> SandboxSettings {
        SandboxSettings {
            mode: self.mode.unwrap_or(defaults.mode),
            allow_network: self.allow_network.unwrap_or(defaults.allow_network),
            allow_downloads: self.allow_downloads.unwrap_or(defaults.allow_downloads),
            allow_documents: self.allow_documents.unwrap_or(defaults.allow_documents),
            extra_paths: self.extra_paths.clone().unwrap_or_else(|| defaults.extra_paths.clone()),
        }
    }
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct GrantedPaths {
    pub read_only: Vec<PathBuf>,
    pub read_write: Vec<PathBuf>,
}

pub fn granted_paths(
    settings: &SandboxSettings,
    downloads: Option<PathBuf>,
    documents: Option<PathBuf>,
) -> GrantedPaths {
    let read_only = [
        downloads.filter(|_| settings.allow_downloads),
        documents.filter(|_| settings.allow_documents),
    ]
    .into_iter()
    .flatten()
    .collect();
    let read_write = settings
        .extra_paths
        .iter()
        .map(|path| path.trim())
        .filter(|path| !path.is_empty())
        .map(PathBuf::from)
        .collect();
    GrantedPaths { read_only, read_write }
}

pub fn should_sandbox(mode: SandboxMode, has_unknown_mods: bool) -> bool {
    match mode {
        SandboxMode::Never => false,
        SandboxMode::Always => true,
        SandboxMode::UnknownMods => has_unknown_mods,
    }
}

#[cfg(desktop)]
pub fn is_known_source(source: &ModSource) -> bool {
    matches!(
        source,
        ModSource::Modrinth { .. } | ModSource::CurseForge { .. } | ModSource::Embedded { .. }
    )
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SplitCommand {
    pub jvm_args: Vec<OsString>,
    pub classpath: Vec<PathBuf>,
    pub main_class: OsString,
    pub game_args: Vec<OsString>,
}

pub fn split_command(args: &[OsString], main_class: &str) -> Option<SplitCommand> {
    let main_index = args.iter().position(|arg| arg == main_class)?;
    let mut jvm_args = Vec::new();
    let mut classpath = Vec::new();
    let mut jvm = args[..main_index].iter();
    while let Some(arg) = jvm.next() {
        if arg == "-cp" || arg == "-classpath" {
            if let Some(value) = jvm.next() {
                classpath.extend(std::env::split_paths(value));
            }
        } else if !is_sandbox_managed(arg) {
            jvm_args.push(arg.clone());
        }
    }
    Some(SplitCommand {
        jvm_args,
        classpath,
        main_class: args[main_index].clone(),
        game_args: args[main_index + 1..].to_vec(),
    })
}

const SANDBOX_MANAGED_OPTIONS: [&str; 5] = [
    "-Djava.library.path",
    "-Djna.tmpdir",
    "-Dorg.lwjgl.system.SharedLibraryExtractPath",
    "-Dio.netty.native.workdir",
    "-Duser.home",
];

fn is_sandbox_managed(arg: &OsStr) -> bool {
    let name = arg.as_encoded_bytes().split(|byte| *byte == b'=').next().unwrap_or_default();
    SANDBOX_MANAGED_OPTIONS.iter().any(|option| option.as_bytes() == name)
}

pub fn swap_access_token(game_args: &mut [OsString], dummy: &str) {
    let mut iter = game_args.iter_mut();
    while let Some(arg) = iter.next() {
        if arg == "--accessToken" {
            if let Some(value) = iter.next() {
                *value = OsString::from(dummy);
            }
        } else if let Some(account_id) = legacy_session_account(arg) {
            *arg = OsString::from(format!("token:{dummy}:{account_id}"));
        }
    }
}

fn legacy_session_account(arg: &OsStr) -> Option<String> {
    let (_, account_id) = arg.to_str()?.strip_prefix("token:")?.rsplit_once(':')?;
    Some(account_id.to_string())
}

const ADD_MODS_PROPERTIES: [&str; 2] = ["-Dfabric.addMods=@", "-Dnrc.addMods=@"];

pub fn add_mods_lists(jvm_args: &[OsString]) -> Vec<PathBuf> {
    jvm_args
        .iter()
        .filter_map(|arg| {
            let arg = arg.to_str()?;
            ADD_MODS_PROPERTIES
                .iter()
                .find_map(|prefix| arg.strip_prefix(prefix))
                .map(PathBuf::from)
        })
        .collect()
}

pub fn listed_mod_files(list: &OsStr) -> Vec<PathBuf> {
    std::fs::read_to_string(list)
        .map(|content| {
            content
                .lines()
                .map(str::trim)
                .filter(|line| !line.is_empty())
                .map(PathBuf::from)
                .collect()
        })
        .unwrap_or_default()
}
