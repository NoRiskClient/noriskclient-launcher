use std::collections::HashMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex};

use modrinth_sandbox::api::{SandboxApiLauncher, SandboxApiService};
use modrinth_sandbox::minecraft::{setup_minecraft_command, MinecraftCommand};
use modrinth_sandbox::{PathRule, SandboxCommand, SandboxEnv, SandboxStdio};
use tokio::sync::oneshot;
use uuid::Uuid;

use crate::config::{standard_meta_dir, ProjectDirsExt, LAUNCHER_DIRECTORY};
use crate::error::{AppError, Result};
use crate::minecraft::launch::sandbox::{
    add_mods_lists, granted_paths, listed_mod_files, split_command, swap_access_token,
    SandboxSettings,
};
use crate::utils::quit_hold::{RunningGame, SANDBOXED_GAMES};
use crate::utils::updater_utils::is_flatpak;

const SANDBOX_API_PORT: u16 = 28891;

#[derive(Default)]
struct Sessions(Mutex<HashMap<Uuid, Arc<str>>>);

impl SandboxApiLauncher for Sessions {
    fn login(&self, uuid: Uuid, token: oneshot::Sender<Arc<str>>) {
        let access_token = self.0.lock().ok().and_then(|sessions| sessions.get(&uuid).cloned());
        if let Some(access_token) = access_token {
            token.send(access_token).ok();
        }
    }
}

static SESSIONS: LazyLock<Arc<Sessions>> = LazyLock::new(Default::default);
static SERVICE: LazyLock<SandboxApiService> = LazyLock::new(|| {
    rustls::crypto::ring::default_provider().install_default().ok();
    SandboxApiService::new(SANDBOX_API_PORT, SESSIONS.clone())
});
static ENV: tokio::sync::Mutex<Option<SandboxEnv>> = tokio::sync::Mutex::const_new(None);

pub fn api_service() -> SandboxApiService {
    SERVICE.clone()
}

pub fn handle_helper_invocation() -> bool {
    match modrinth_sandbox::helper::run_default() {
        Ok(handled) => handled,
        Err(e) => {
            eprintln!("Sandbox helper failed: {e:#}");
            std::process::exit(1);
        }
    }
}

async fn sandbox_env() -> std::result::Result<SandboxEnv, String> {
    if is_flatpak() {
        return Err("the Flatpak version of the launcher does not support it yet".to_string());
    }
    let mut env = ENV.lock().await;
    if let Some(env) = env.as_ref() {
        return Ok(env.clone());
    }
    let created = SandboxEnv::new().await.map_err(|e| format!("{e:#}"))?;
    *env = Some(created.clone());
    Ok(created)
}

pub async fn unavailable_reason() -> Option<String> {
    sandbox_env().await.err()
}

pub struct SandboxLaunch {
    pub env: SandboxEnv,
    pub command: SandboxCommand,
}

pub struct SandboxInput<'a> {
    pub command: &'a std::process::Command,
    pub main_class: &'a str,
    pub java_path: &'a Path,
    pub instance_path: &'a Path,
    pub natives_path: PathBuf,
    pub account: Option<(Uuid, String)>,
    pub settings: &'a SandboxSettings,
}

pub async fn prepare(input: SandboxInput<'_>) -> Result<SandboxLaunch> {
    let env = sandbox_env().await.map_err(|reason| {
        AppError::Other(format!(
            "This profile runs in the sandbox, but sandboxing is unavailable on this system: {reason}"
        ))
    })?;

    let args: Vec<OsString> = input.command.get_args().map(OsString::from).collect();
    let mut split = split_command(&args, input.main_class).ok_or_else(|| {
        AppError::Other("Could not find the main class in the game command".to_string())
    })?;

    let api_child = input.account.map(|(uuid, access_token)| {
        if let Ok(mut sessions) = SESSIONS.0.lock() {
            sessions.insert(uuid, access_token.into());
        }
        let child = api_service().start(uuid);
        swap_access_token(&mut split.game_args, &child.get_dummy_access_token());
        child
    });

    let jre_path = input
        .java_path
        .parent()
        .and_then(Path::parent)
        .ok_or_else(|| {
            AppError::Other(format!(
                "Could not find the Java runtime folder of {}",
                input.java_path.display()
            ))
        })?
        .to_path_buf();

    let meta = LAUNCHER_DIRECTORY.meta_dir();
    let mut read_only_paths = vec![
        meta.join("libraries"),
        meta.join("runtime"),
        meta.join("mod_cache"),
    ];
    for list in add_mods_lists(&split.jvm_args) {
        read_only_paths.extend(listed_mod_files(list.as_os_str()));
        read_only_paths.push(list);
    }
    let mut read_write_paths = vec![
        meta.join("discord"),
        meta.join("assets").join("noriskclient"),
    ];
    for dir in &read_write_paths {
        std::fs::create_dir_all(dir).ok();
    }
    let granted = granted_paths(input.settings, dirs::download_dir(), dirs::document_dir());
    for path in granted.read_only.iter().chain(&granted.read_write) {
        if !path.is_dir() {
            log::warn!("[Sandbox] Skipping missing folder {}", path.display());
        }
    }
    read_only_paths.extend(granted.read_only.into_iter().filter(|path| path.is_dir()));
    read_write_paths.extend(granted.read_write.into_iter().filter(|path| path.is_dir()));

    let mut minecraft = MinecraftCommand::default();
    minecraft.sandbox_api_child = api_child;
    minecraft.jre_path = jre_path;
    minecraft.classpath = split.classpath;
    minecraft.natives_path = input.natives_path;
    minecraft.assets_path = meta.join("assets");
    minecraft.instance_path = input.instance_path.to_path_buf();
    minecraft.persistent_dir = Some(meta.join("sandbox").join("data"));
    minecraft.launcher_files_dir = Some(meta.join("sandbox").join("launcher"));
    minecraft.read_only_paths = read_only_paths;
    minecraft.read_write_paths = read_write_paths;
    minecraft.allow_network = input.settings.allow_network;
    minecraft.path_rules = vec![
        PathRule::SoftBlock(LAUNCHER_DIRECTORY.root_dir()),
        PathRule::SoftBlock(meta.clone()),
        PathRule::SoftBlock(standard_meta_dir()),
        PathRule::HardBlock(LAUNCHER_DIRECTORY.root_dir().join("accounts.json")),
    ];
    minecraft.jvm_args = split.jvm_args.into_iter().map(Into::into).collect();
    minecraft.main_class = split.main_class.into();
    minecraft.main_class_args = split.game_args.into_iter().map(Into::into).collect();
    minecraft.extra_environment = input
        .command
        .get_envs()
        .filter_map(|(key, value)| Some((key.to_os_string().into(), value?.to_os_string().into())))
        .collect();
    minecraft.stdin = SandboxStdio::Null;
    minecraft.stdout = SandboxStdio::Pipe;
    minecraft.stderr = SandboxStdio::Pipe;

    for dir in [&minecraft.persistent_dir, &minecraft.launcher_files_dir].into_iter().flatten() {
        std::fs::create_dir_all(dir).ok();
    }

    let command = setup_minecraft_command(minecraft)
        .await
        .map_err(|e| AppError::Other(format!("Could not set up the sandbox: {e:#}")))?;
    Ok(SandboxLaunch { env, command })
}

pub enum GameCommand {
    Native(std::process::Command),
    Sandboxed(SandboxLaunch),
}

pub enum GameChild {
    Native(tokio::process::Child),
    Sandboxed(modrinth_sandbox::SandboxChild, RunningGame),
}

pub type GameOutput = Box<dyn tokio::io::AsyncRead + Unpin + Send>;

impl GameChild {
    pub fn id(&self) -> Option<u32> {
        match self {
            GameChild::Native(child) => child.id(),
            GameChild::Sandboxed(child, _) => child.id(),
        }
    }

    pub fn take_output(&mut self) -> (Option<GameOutput>, Option<GameOutput>) {
        match self {
            GameChild::Native(child) => (
                child.stdout.take().map(|pipe| Box::new(pipe) as GameOutput),
                child.stderr.take().map(|pipe| Box::new(pipe) as GameOutput),
            ),
            GameChild::Sandboxed(child, _) => (
                child.stdout.take().map(async_pipe),
                child.stderr.take().map(async_pipe),
            ),
        }
    }

    pub async fn wait(&mut self) -> std::result::Result<Option<i32>, String> {
        match self {
            GameChild::Native(child) => child.wait().await.map(|status| status.code()).map_err(|e| e.to_string()),
            GameChild::Sandboxed(child, _) => child.wait().await.map(|status| status.code()).map_err(|e| format!("{e:#}")),
        }
    }
}

#[cfg(unix)]
fn async_pipe(reader: std::io::PipeReader) -> GameOutput {
    match tokio::net::unix::pipe::Receiver::from_owned_fd(reader.into()) {
        Ok(receiver) => Box::new(receiver),
        Err(e) => {
            log::warn!("[Sandbox] Could not read the game output asynchronously: {}", e);
            Box::new(tokio::io::empty())
        }
    }
}

#[cfg(not(unix))]
fn async_pipe(mut reader: std::io::PipeReader) -> GameOutput {
    use std::io::Read;
    use tokio::io::AsyncWriteExt;
    let (mut writer, output) = tokio::io::duplex(64 * 1024);
    let runtime = tokio::runtime::Handle::current();
    std::thread::spawn(move || {
        let mut buf = [0u8; 8192];
        loop {
            match reader.read(&mut buf) {
                Ok(0) | Err(_) => break,
                Ok(n) => {
                    if runtime.block_on(writer.write_all(&buf[..n])).is_err() {
                        break;
                    }
                }
            }
        }
    });
    Box::new(output)
}

impl GameCommand {
    pub async fn spawn(self) -> Result<GameChild> {
        match self {
            GameCommand::Native(command) => {
                let program = command.get_program().to_string_lossy().into_owned();
                tokio::process::Command::from(command)
                    .spawn()
                    .map(GameChild::Native)
                    .map_err(|e| AppError::ProcessSpawnFailed(format!("{program}: {e}")))
            }
            GameCommand::Sandboxed(launch) => launch
                .env
                .spawn(launch.command)
                .await
                .map(|child| GameChild::Sandboxed(child, SANDBOXED_GAMES.game_started()))
                .map_err(|e| AppError::ProcessSpawnFailed(format!("{e:#}"))),
        }
    }
}
