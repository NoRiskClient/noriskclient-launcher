use crate::config::{ProjectDirsExt, LAUNCHER_DIRECTORY};
use crate::error::{AppError, Result};
use crate::minecraft::downloads::mc_natives_download::MinecraftNativesDownloadService;
use crate::minecraft::downloads::norisk_asset_bucket::NoriskAssetBucket;
use crate::minecraft::downloads::norisk_natives_download::NoriskNativesDownloadService as Natives;
use crate::minecraft::downloads::mod_resolver::ModResolutionReport;
use crate::minecraft::dto::piston_meta::PistonMeta;
use crate::minecraft::launch::launch_summary::LaunchSummary;
use crate::minecraft::launch::quick_play::quick_play_arguments;
use crate::minecraft::launch::sandbox::{is_known_source, should_sandbox, SandboxMode};
use crate::minecraft::launch::sandbox_runtime::{self, GameCommand, SandboxInput};
use crate::minecraft::minecraft_auth::Credentials;
use crate::minecraft::ClasspathBuilder;
use crate::minecraft::{window_arguments, GameArguments};
use crate::minecraft::JvmArguments;
use crate::minecraft::{sets_gc, DEFAULT_GC_ARGS};
use crate::minecraft::installer::emit_progress_event;
use crate::state::event_state::EventType;
use crate::state::profile_state::{ImageSource, ModLoader, Profile, ProfileBanner, WindowSize};
use crate::state::state_manager::State;
use crate::utils::api_base::{PROD_DOMAIN, STAGING_DOMAIN};
use crate::utils::crash_reports::launch_marker;
use crate::utils::mod_cache_cleanup::remove_broken_fabric_files;
use log::{info, warn};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;
use uuid::Uuid;

pub struct MinecraftLaunchParameters {
    pub main_class: String,
    pub loader_version: Option<String>,
    pub additional_libraries: Vec<PathBuf>,
    pub game_assets: PathBuf,
    pub additional_jvm_args: Vec<String>,
    pub additional_game_args: Vec<String>,
    pub custom_client_jar: Option<PathBuf>,
    pub old_minecraft_arguments: Option<String>,
    pub profile_id: Uuid,
    pub memory_max_mb: u32,
    pub is_experimental_mode: bool,
    pub resolution: Option<WindowSize>,
    pub fullscreen: bool,
    pub quick_play_singleplayer: Option<String>,
    pub quick_play_multiplayer: Option<String>,
    pub mod_resolution: Option<ModResolutionReport>,
}

impl MinecraftLaunchParameters {
    pub fn new(profile_id: Uuid, memory_max_mb: u32) -> Self {
        Self {
            main_class: String::new(),
            loader_version: None,
            additional_libraries: Vec::new(),
            game_assets: LAUNCHER_DIRECTORY.meta_dir().join("assets"),
            additional_jvm_args: Vec::new(),
            additional_game_args: Vec::new(),
            custom_client_jar: None,
            old_minecraft_arguments: None,
            profile_id,
            memory_max_mb,
            is_experimental_mode: false,
            resolution: None,
            fullscreen: false,
            quick_play_singleplayer: None,
            quick_play_multiplayer: None,
            mod_resolution: None,
        }
    }

    pub fn with_mod_resolution(mut self, report: ModResolutionReport) -> Self {
        self.mod_resolution = Some(report);
        self
    }

    pub fn with_main_class(mut self, main_class: &str) -> Self {
        self.main_class = main_class.to_string();
        self
    }

    pub fn with_loader_version(mut self, version: Option<String>) -> Self {
        self.loader_version = version;
        self
    }

    pub fn with_additional_libraries(mut self, libraries: Vec<PathBuf>) -> Self {
        self.additional_libraries = libraries;
        self
    }

    pub fn with_game_assets(mut self, game_assets: PathBuf) -> Self {
        self.game_assets = game_assets;
        self
    }

    pub fn with_additional_jvm_args(mut self, args: Vec<String>) -> Self {
        self.additional_jvm_args = args;
        self
    }

    pub fn with_additional_game_args(mut self, args: Vec<String>) -> Self {
        self.additional_game_args = args;
        self
    }

    pub fn with_custom_client_jar(mut self, jar_path: PathBuf) -> Self {
        self.custom_client_jar = Some(jar_path);
        self
    }

    pub fn with_old_minecraft_arguments(mut self, args: Option<String>) -> Self {
        self.old_minecraft_arguments = args;
        self
    }

    pub fn with_experimental_mode(mut self, is_experimental: bool) -> Self {
        self.is_experimental_mode = is_experimental;
        self
    }

    pub fn with_resolution(mut self, res: Option<WindowSize>) -> Self {
        self.resolution = res;
        self
    }

    pub fn with_fullscreen(mut self, fullscreen: bool) -> Self {
        self.fullscreen = fullscreen;
        self
    }

    pub fn with_quick_play_singleplayer(mut self, world_name: String) -> Self {
        self.quick_play_singleplayer = Some(world_name);
        self
    }

    pub fn with_quick_play_multiplayer(mut self, server_address: String) -> Self {
        self.quick_play_multiplayer = Some(server_address);
        self
    }
}

pub fn point_client_at_backend(command: &mut Command, domain: &str) {
    if [PROD_DOMAIN, STAGING_DOMAIN].contains(&domain) {
        command.env_remove("NORISK_DOMAIN");
    } else {
        info!("[NoRisk Launcher] Using dev server: {}", domain);
        command.env("NORISK_DOMAIN", domain);
    }
}

/// Resolves a profile banner to an absolute file path or URL string.
/// Returns None if the banner is None or cannot be resolved.
fn resolve_profile_banner_path(
    banner: &Option<ProfileBanner>,
    _profile_id: Uuid,
    profile_path: &Path,
) -> Option<String> {
    let banner = banner.as_ref()?;

    match &banner.source {
        ImageSource::Url { url } => Some(url.clone()),
        ImageSource::Base64 { data, mime_type } => {
            let mime = mime_type.clone().unwrap_or_else(|| "image/png".to_string());
            let clean_data = data.replace("\n", "").replace("\r", "").replace(" ", "");
            Some(format!("data:{};base64,{}", mime, clean_data))
        }
        ImageSource::AbsolutePath { path } => {
            let path_buf = PathBuf::from(path);
            if path_buf.exists() {
                Some(path_buf.to_string_lossy().to_string())
            } else {
                warn!("Profile banner absolute path does not exist: {:?}", path_buf);
                None
            }
        }
        ImageSource::RelativePath { path } => {
            let launcher_dir = LAUNCHER_DIRECTORY.root_dir();
            let full_path = launcher_dir.join(path);
            if full_path.exists() {
                Some(full_path.to_string_lossy().to_string())
            } else {
                warn!("Profile banner relative path does not exist: {:?}", full_path);
                None
            }
        }
        ImageSource::RelativeProfile { path } => {
            let full_path = profile_path.join(path);
            if full_path.exists() {
                Some(full_path.to_string_lossy().to_string())
            } else {
                warn!("Profile banner profile-relative path does not exist: {:?}", full_path);
                None
            }
        }
    }
}

fn clear_latest_log(game_directory: &Path) {
    let latest_log = game_directory.join("logs").join("latest.log");
    if !latest_log.exists() {
        return;
    }
    match std::fs::remove_file(&latest_log) {
        Ok(()) => info!("Cleared previous latest.log before launch"),
        Err(e) => warn!("Failed to clear latest.log before launch: {}", e),
    }
}

async fn has_unknown_mods(state: &State, profile: &Profile, instance_path: &Path) -> bool {
    if profile.mods.iter().any(|m| m.enabled && !is_known_source(&m.source)) {
        return true;
    }
    #[allow(deprecated)]
    match state.profile_manager.list_custom_mods(profile).await {
        Ok(custom_mods) if custom_mods.iter().any(|m| m.is_enabled) => return true,
        Ok(_) => {}
        Err(e) => {
            warn!("[Sandbox] Could not list custom mods, treating them as unknown: {}", e);
            return true;
        }
    }
    !crate::minecraft::downloads::mod_resolver::collect_instance_root_mods(instance_path)
        .await
        .is_empty()
}

pub struct MinecraftLauncher {
    java_path: PathBuf,
    game_directory: PathBuf,
    credentials: Option<Credentials>,
}

impl MinecraftLauncher {
    pub fn new(
        java_path: PathBuf,
        game_directory: PathBuf,
        credentials: Option<Credentials>,
    ) -> Self {
        Self {
            java_path,
            game_directory,
            credentials,
        }
    }

    fn process_old_arguments(
        &self,
        minecraft_arguments: Option<String>,
        game_args: &GameArguments,
    ) -> Option<Vec<String>> {
        minecraft_arguments.map(|args_string| {
            args_string
                .split_whitespace()
                .map(|argument| game_args.replace_variables(argument))
                .collect()
        })
    }

    // Helper function to create a loggable string from a Command, redacting sensitive info.
    fn create_loggable_command_string(command: &std::process::Command) -> String {
        let mut parts: Vec<String> = Vec::new();

        // Program
        let program_os_str = command.get_program();
        let program_str = program_os_str.to_string_lossy();
        if program_str.contains(' ') || program_str.contains('\"') {
            // Quote if contains space or quote
            parts.push(format!("\"{}\"", program_str.replace('\"', "\\\"")));
        } else {
            parts.push(program_str.into_owned());
        }

        // Arguments
        let mut args_iter = command.get_args().peekable();
        while let Some(arg_os_str) = args_iter.next() {
            let arg_str = arg_os_str.to_string_lossy().into_owned();

            if arg_str.starts_with("-Dnorisk.token=") {
                parts.push("-Dnorisk.token=*****".to_string());
            } else if arg_str.starts_with("token:") {
                parts.push("token:*****".to_string());
            } else if arg_str == "--accessToken" {
                parts.push(arg_str); // Push "--accessToken"
                if args_iter.peek().is_some() {
                    args_iter.next(); // Consume the actual token value
                    parts.push("*****".to_string()); // Push the redacted placeholder
                }
            } else {
                // Quote if contains space, is empty, or contains a double quote itself.
                // The check for double quote in arg_str itself is important to ensure it gets quoted.
                if arg_str.contains(' ') || arg_str.is_empty() || arg_str.contains('\"') {
                    parts.push(format!("\"{}\"", arg_str.replace('\"', "\\\"")));
                // Escape inner quotes
                } else {
                    parts.push(arg_str);
                }
            }
        }
        parts.join(" ")
    }

    pub async fn launch(
        &self,
        piston_meta: &PistonMeta,
        params: MinecraftLaunchParameters,
        profile: Option<Profile>,
        summary: &LaunchSummary,
    ) -> Result<()> {
        let command_start = Instant::now();
        let state = State::get().await?;
        let process_manager = &state.process_manager;

        // Remove fetching the profile just for RAM
        // let profile = state.profile_manager.get_profile(params.profile_id).await?;
        // let settings = &profile.settings;

        // 2. Java-Befehl initialisieren (mit wrapper support)
        let launcher_config = state.config_manager.get_config().await;
        let mut command = match launcher_config.hooks.wrapper {
            Some(wrapper) => {
                info!("Using wrapper command: {}", wrapper);
                {
                    let mut it = Command::new(wrapper);
                    it.arg(&self.java_path);
                    it
                }
            }
            None => Command::new(&self.java_path),
        };
        command.current_dir(&self.game_directory);

        #[cfg(target_os = "linux")]
        crate::utils::appimage_env::restore_host_std(&mut command);

        #[cfg(target_os = "linux")]
        if launcher_config.clips.enabled {
            let hook = crate::utils::capture_runtime::gl_hook_env();
            if !hook.is_empty() {
                info!("Preloading the clip hook into the game");
                command.envs(hook);
            }
        }

        let natives_path = MinecraftNativesDownloadService::new().natives_dir(&piston_meta.libraries, &piston_meta.id);

        // Build classpath first as it's needed for JVM arguments
        let classpath = if let Some(client_jar) = params.custom_client_jar {
            ClasspathBuilder::new(&piston_meta.id)
                .add_additional_libraries(&params.additional_libraries, 1)
                .add_piston_libraries(&piston_meta.libraries)
                .set_custom_client_jar(client_jar)
                .build()
        } else {
            ClasspathBuilder::new(&piston_meta.id)
                .add_additional_libraries(&params.additional_libraries, 1)
                .add_piston_libraries(&piston_meta.libraries)
                .build()
        };

        // Create JVM arguments processor
        let jvm_args = JvmArguments::new(
            natives_path.clone(),
            "noriskclient-launcher".to_string(),
            "3.0.0".to_string(),
            classpath.clone(),
        );

        // Process and add JVM arguments
        info!("Processing JVM arguments:");
        let mut has_classpath = false;
        let mut has_natives = false;

        if let Some(arguments) = &piston_meta.arguments {
            let processed_jvm_args = jvm_args.process_arguments(&arguments.jvm);
            for arg in &processed_jvm_args {
                command.arg(arg);
                if arg == "-cp" {
                    has_classpath = true;
                }
                if arg.starts_with("-Djava.library.path=") {
                    has_natives = true;
                }
            }
        }

        info!("Adding RAM JVM argument: -Xmx{}M", params.memory_max_mb);
        command.arg(format!("-Xmx{}M", params.memory_max_mb));

        //fix for https://github.com/NoRiskClient/issues/issues/2357
        if sets_gc(params.additional_jvm_args.iter().map(String::as_str)) {
            info!("Custom GC detected in JVM arguments, skipping default G1GC flags");
        } else {
            command.args(DEFAULT_GC_ARGS);
        }

        command.arg("-Dnorisk.discordOverlayEmuFix=' net.minecraft.client.main.Main '");

        // Add NoRisk client specific parameters
        // Only add token if we have credentials AND a NoRisk pack is selected in the profile
        let has_norisk_pack = profile.as_ref().and_then(|p| p.selected_norisk_pack_id.as_ref()).is_some();

        // Add profile name for ingame display
        if let Some(p) = &profile {
            command.arg(format!("-Dnorisk.profile.name={}", p.name));
            if let Some(pack_id) = p.selected_norisk_pack_id.as_ref() {
                command.arg(format!("-Dnorisk.pack={}", pack_id));
            }
        }

        // Pass meta dir to game client for shared Discord state file
        command.arg(format!("-Dnorisk.meta.dir={}", crate::config::LAUNCHER_DIRECTORY.meta_dir().display()));

        let effective_pack = match &profile {
            Some(p) => p.effective_norisk_pack_id().await,
            None => None,
        };
        if let Some(pack_id) = effective_pack.as_deref() {
            command.arg(format!(
                "-Dnrc.assets.dir={}",
                NoriskAssetBucket::default_root().display()
            ));

            let packs_config = state.norisk_pack_manager.get_config().await;
            match packs_config.get_resolved_pack_definition(pack_id) {
                Ok(pack_def) if !pack_def.assets.is_empty() => {
                    command.arg(format!("-Dnrc.assets.bucket={}", pack_def.assets.join(",")));
                }
                Ok(_) => {}
                Err(e) => log::warn!("[launcher] Resolving pack '{}' for nrc.assets.bucket failed: {}", pack_id, e),
            }
        }

        point_client_at_backend(&mut command, &crate::utils::api_base::domain(params.is_experimental_mode));

        if let Some(creds) = &self.credentials {
            if has_norisk_pack {
                // Get the appropriate NoRisk token based on experimental mode setting
                if let Some(norisk_token) = creds.norisk_credentials.current_token(params.is_experimental_mode) {
                    info!("[NoRisk Launcher] Adding NoRisk token to launch parameters");
                    command.arg(format!("-Dnorisk.token={}", norisk_token.value));
                } else {
                    info!("[NoRisk Launcher] No NoRisk token available for the selected mode");
                }

                // Add experimental mode parameter
                info!(
                    "[NoRisk Launcher] Setting experimental mode: {}",
                    params.is_experimental_mode
                );
                command.arg(format!(
                    "-Dnorisk.experimental={}",
                    params.is_experimental_mode
                ));

                // Forward the launcher's analytics opt-in (config flag) to the in-game client.
                let enable_analytics = state.config_manager.get_config().await.enable_analytics;
                command.arg(format!("-Dnorisk.analytics.enabled={}", enable_analytics));
            } else {
                info!("[NoRisk Launcher] No NoRisk pack selected, skipping NoRisk token and experimental mode parameters");
            }
        } else {
            info!("[NoRisk Launcher] No credentials available, skipping NoRisk parameters");
        }

        if let Some(creds) = &self.credentials {
            if let Err(e) = state.minecraft_account_manager_v2.ensure_fresh_twitch_token(creds.id).await {
                warn!("[Twitch] Could not refresh the Twitch token: {}", e);
            }
        }

        if let Some(dir) = Natives::ffmpeg_dir() {
            info!("[NRC Natives] Passing ffmpeg natives directory to the game: {}", dir.display());
            command.arg(format!("-Dnrc.ffmpeg.natives={}", dir.display()));
        }

        // Add per-loader mods-folder JVM argument so the loader picks up jars from the
        // launcher-managed per-version directory (analogous to fabric.modsFolder, mirrored
        // for Forge/NeoForge via nrc-forgeloader's -Dnrc.modsFolder).
        // Note: complementary to addMods=@<meta>, both sources are merged by the loader.
        if let Some(p_ref) = &profile {
            let prop: Option<&str> = match p_ref.loader {
                crate::state::profile_state::ModLoader::Fabric => Some("fabric.modsFolder"),
                crate::state::profile_state::ModLoader::Forge
                | crate::state::profile_state::ModLoader::NeoForge => Some("nrc.modsFolder"),
                _ => None,
            };
            if let Some(prop) = prop {
                match state.profile_manager.get_profile_mods_path(p_ref) {
                    Ok(mods_path) => {
                        let mods_path_str = mods_path.to_string_lossy().replace("\\", "/");
                        let mods_arg = format!("-D{}={}", prop, mods_path_str);
                        info!("Adding mods folder JVM argument: {}", mods_arg);
                        command.arg(mods_arg);
                    }
                    Err(e) => {
                        warn!(
                            "Could not get mods path for profile '{}' (ID: {}): {}. Mods folder argument will not be set.",
                            p_ref.name, p_ref.id, e
                        );
                    }
                }
            }
        }

        let process_id = Uuid::new_v4();
        command.arg(launch_marker(process_id));

        // Add additional JVM arguments
        for arg in params.additional_jvm_args {
            command.arg(arg);
        }

        // Add classpath if not already set
        if !has_classpath {
            command.arg("-cp").arg(&classpath);
        }

        // Add natives path if not already set
        if !has_natives {
            command.arg(format!(
                "-Djava.library.path={}",
                natives_path.to_string_lossy().replace("\\", "/")
            ));
        }

        // Add main class
        command.arg(&params.main_class);

        // Create game arguments processor
        let game_args = GameArguments::new(
            self.credentials.clone(),
            piston_meta.id.clone(),
            self.game_directory.clone(),
            piston_meta.version_type.clone(),
            piston_meta.asset_index.id.clone(),
            params.game_assets.clone(),
        );

        // Process and add game arguments
        if let Some(arguments) = &piston_meta.arguments {
            let processed_args = game_args.process_arguments(&arguments.game);
            for arg in processed_args {
                command.arg(arg);
            }
        } else if let Some(processed_args) =
            self.process_old_arguments(params.old_minecraft_arguments, &game_args)
        {
            for arg in processed_args {
                command.arg(arg);
            }
        }

        command.args(window_arguments(params.resolution.as_ref(), params.fullscreen));

        command.args(
            quick_play_arguments(
                piston_meta,
                params.quick_play_singleplayer.as_deref(),
                params.quick_play_multiplayer.as_deref(),
                &params.additional_game_args,
            )
            .await,
        );

        // Add additional game arguments (from profile's extra_game_args)
        for arg in params.additional_game_args {
            command.arg(arg);
        }

        // Log the command before execution, with sensitive information redacted.
        let loggable_command_view = Self::create_loggable_command_string(&command);
        info!("Executing command: {}", loggable_command_view);
        summary.record_phase("launch/command", command_start.elapsed().as_millis());

        let sandbox = match &profile {
            Some(p) => {
                let settings = p.settings.sandbox.apply(&state.config_manager.get_config().await.sandbox);
                let unknown = settings.mode == SandboxMode::UnknownMods
                    && summary
                        .launch_step("unknown mods", has_unknown_mods(&state, p, &self.game_directory))
                        .await;
                should_sandbox(settings.mode, unknown).then_some(settings)
            }
            None => None,
        };
        let game_command = if let Some(sandbox) = sandbox {
            if command.get_program() != self.java_path.as_os_str() {
                return Err(AppError::Other(
                    "A wrapper command cannot be used while the profile runs in the sandbox".to_string(),
                ));
            }
            info!("[Sandbox] Starting the game in the sandbox");
            GameCommand::Sandboxed(
                summary
                    .launch_step(
                        "sandbox",
                        sandbox_runtime::prepare(SandboxInput {
                            command: &command,
                            main_class: &params.main_class,
                            java_path: &self.java_path,
                            instance_path: &self.game_directory,
                            natives_path: natives_path.clone(),
                            account: self.credentials.as_ref().map(|c| (c.id, c.access_token.clone())),
                            settings: &sandbox,
                        }),
                    )
                    .await?,
            )
        } else {
            GameCommand::Native(command)
        };

        // Extract account information from credentials
        let (account_uuid, account_name) = if let Some(creds) = &self.credentials {
            (Some(creds.id.to_string()), Some(creds.username.clone()))
        } else {
            (None, None)
        };

        // Extract optional profile information for process metadata
        let effective_pack = match &profile {
            Some(p) => summary.launch_step("pack", p.effective_norisk_pack_id()).await,
            None => None,
        };
        // Snapshot mod manifest (incl. disabled) for crash analysis.
        let crash_mods = match &profile {
            Some(p) => {
                summary
                    .launch_step(
                        "crash mod list",
                        crate::state::process_state::build_crash_mod_manifest(
                            p,
                            &state,
                            params.mod_resolution.as_ref(),
                        ),
                    )
                    .await
            }
            None => Vec::new(),
        };
        let crash_modpack = profile
            .as_ref()
            .and_then(crate::state::process_state::crash_modpack_info);
        let (profile_loader, profile_loader_version, profile_norisk_pack, profile_name, profile_image_url) =
            match profile {
                Some(p) => {
                    // Resolve profile banner image path
                    let image_url = summary
                        .launch_step("banner", async {
                            resolve_profile_banner_path(
                                &p.banner,
                                params.profile_id,
                                &self.game_directory,
                            )
                        })
                        .await;
                    (
                        Some(p.loader.as_str().to_string()),
                        params.loader_version,
                        effective_pack,
                        Some(p.name),
                        image_url,
                    )
                }
                None => (None, None, None, None, None),
            };

        // Get post-exit hook from config at launch time (not at exit time)
        let launcher_config = state.config_manager.get_config().await;
        let post_exit_hook = launcher_config.hooks.post_exit.clone();

        let unpack_turn = if profile_loader.as_deref() == Some(ModLoader::Fabric.as_str()) {
            let say_waiting = async {
                emit_progress_event(
                    &state,
                    EventType::LaunchingMinecraft,
                    params.profile_id,
                    "Waiting for another game in this folder to finish loading its mods...",
                    0.0,
                    None,
                )
                .await
                .ok();
            };
            let turn = summary
                .launch_step(
                    "wait for other game",
                    process_manager.unpack_turns.wait(&self.game_directory, say_waiting),
                )
                .await;
            remove_broken_fabric_files(&self.game_directory, &piston_meta.id, summary).await;
            Some(turn)
        } else {
            None
        };

        summary
            .launch_step("old game log", async { clear_latest_log(&self.game_directory) })
            .await;

        // Start the process using ProcessManager with additional metadata
        let start = process_manager.start_process(
            process_id,
            params.profile_id,
            game_command,
            account_uuid,
            account_name,
            Some(piston_meta.id.clone()),
            profile_loader,
            profile_loader_version,
            profile_norisk_pack,
            profile_name,
            profile_image_url,
            post_exit_hook,
            params.memory_max_mb,
            crash_mods,
            crash_modpack,
            unpack_turn,
        );
        summary.launch_step("start process", start).await?;

        Ok(())
    }
}
