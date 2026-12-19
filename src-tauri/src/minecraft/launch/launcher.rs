use crate::config::{ProjectDirsExt, LAUNCHER_DIRECTORY};
use crate::error::{AppError, Result};
use crate::minecraft::downloads::norisk_natives_download::NoriskNativesDownloadService as Natives;
use crate::minecraft::downloads::mod_resolver::ModResolutionReport;
use crate::minecraft::dto::piston_meta::PistonMeta;
use crate::minecraft::launch::sandbox::{is_known_source, should_sandbox, SandboxMode};
use crate::minecraft::launch::sandbox_runtime::{self, GameCommand, SandboxInput};
use crate::minecraft::minecraft_auth::Credentials;
use crate::minecraft::ClasspathBuilder;
use crate::minecraft::GameArguments;
use crate::minecraft::JvmArguments;
use crate::minecraft::{sets_gc, DEFAULT_GC_ARGS};
use crate::state::profile_state::{ImageSource, Profile, ProfileBanner, WindowSize};
use crate::state::state_manager::State;
use crate::utils::mod_cache_cleanup::remove_broken_jars;
use log::{info, warn};
use std::path::{Path, PathBuf};
use std::process::Command;
use uuid::Uuid;

pub struct MinecraftLaunchParameters {
    pub main_class: String,
    pub additional_libraries: Vec<PathBuf>,
    pub additional_jvm_args: Vec<String>,
    pub additional_game_args: Vec<String>,
    pub custom_client_jar: Option<PathBuf>,
    pub old_minecraft_arguments: Option<String>,
    pub profile_id: Uuid,
    pub memory_max_mb: u32,
    pub is_experimental_mode: bool,
    pub resolution: Option<WindowSize>,
    pub quick_play_singleplayer: Option<String>,
    pub quick_play_multiplayer: Option<String>,
    pub mod_resolution: Option<ModResolutionReport>,
}

impl MinecraftLaunchParameters {
    pub fn new(profile_id: Uuid, memory_max_mb: u32) -> Self {
        Self {
            main_class: String::new(),
            additional_libraries: Vec::new(),
            additional_jvm_args: Vec::new(),
            additional_game_args: Vec::new(),
            custom_client_jar: None,
            old_minecraft_arguments: None,
            profile_id,
            memory_max_mb,
            is_experimental_mode: false,
            resolution: None,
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

    pub fn with_additional_libraries(mut self, libraries: Vec<PathBuf>) -> Self {
        self.additional_libraries = libraries;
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

    pub fn with_quick_play_singleplayer(mut self, world_name: String) -> Self {
        self.quick_play_singleplayer = Some(world_name);
        self
    }

    pub fn with_quick_play_multiplayer(mut self, server_address: String) -> Self {
        self.quick_play_multiplayer = Some(server_address);
        self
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
        piston_meta: &PistonMeta,
    ) -> Option<Vec<String>> {
        minecraft_arguments.map(|args_string| {
            info!("Processing old format arguments (with advanced splitting):");

            // 1. Create the helper to resolve variables
            let game_args_resolver = GameArguments::new(
                self.credentials.clone(),
                piston_meta.id.clone(),
                self.game_directory.clone(),
                piston_meta.version_type.clone(),
                piston_meta.asset_index.id.clone(),
            );

            // 2. Split the *original* string by whitespace
            let tokens = args_string.split_whitespace();

            // 3. Iterate and replace variables in each token
            let mut processed_args: Vec<String> = Vec::new();
            for token in tokens {
                // Use the resolver's method for each token
                processed_args.push(game_args_resolver.replace_variables(token));
            }

            info!("Processed old arguments: {:?}", processed_args);
            processed_args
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
    ) -> Result<()> {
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

        // Define paths
        let natives_path = LAUNCHER_DIRECTORY.meta_dir()
            .join("natives")
            .join(&piston_meta.id);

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

        // Hand off asset management to the in-game client only for packs whose
        // client owns asset management (see `client_managed_assets`). Every
        // other pack runs the legacy launcher-side asset pipeline — passing the
        // props there would double-write the cache alongside it.
        let effective_pack = match &profile {
            Some(p) => p.effective_norisk_pack_id().await,
            None => None,
        };
        if effective_pack
            .as_deref()
            .map(crate::minecraft::downloads::client_managed_assets)
            .unwrap_or(false)
        {
            let pack_id = effective_pack.as_deref().unwrap();

            // Layout matches norisk_assets_download.rs
            // (`<meta>/assets/noriskclient/<bucket>/objects/...`) so any blob
            // we've already downloaded is reusable as-is.
            let assets_root = crate::config::LAUNCHER_DIRECTORY
                .meta_dir()
                .join("assets")
                .join("noriskclient");
            command.arg(format!("-Dnrc.assets.dir={}", assets_root.display()));

            // Bucket list comes from the resolved pack's `assets` field
            // (norisk_modpacks.json). Order is base→priority — client overlays
            // the last entry on top, falling back per-asset.
            let packs_config = state.norisk_pack_manager.get_config().await;
            match packs_config.get_resolved_pack_definition(pack_id) {
                Ok(pack_def) if !pack_def.assets.is_empty() => {
                    command.arg(format!("-Dnrc.assets.bucket={}", pack_def.assets.join(",")));
                }
                Ok(_) => {}
                Err(e) => log::warn!("[launcher] Resolving pack '{}' for nrc.assets.bucket failed: {}", pack_id, e),
            }
        } else {
            info!("[launcher] pack not client-managed — running legacy asset pipeline, omitting -Dnrc.assets.* JVM args");
        }

        if let Some(creds) = &self.credentials {
            if has_norisk_pack {
                // Get the appropriate NoRisk token based on experimental mode setting
                if let Some(norisk_token) = if params.is_experimental_mode {
                    info!("[NoRisk Launcher] Using experimental mode token");
                    creds
                        .norisk_credentials
                        .experimental
                        .as_ref()
                        .map(|t| &t.value)
                } else {
                    info!("[NoRisk Launcher] Using production mode token");
                    creds
                        .norisk_credentials
                        .production
                        .as_ref()
                        .map(|t| &t.value)
                } {
                    info!("[NoRisk Launcher] Adding NoRisk token to launch parameters");
                    command.arg(format!("-Dnorisk.token={}", norisk_token));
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
                // The client reads NORISK_DOMAIN and talks to api., ws., ugc. below it.
                if params.is_experimental_mode {
                    if let Some(dev_server) = state.config_manager.get_config().await.dev_server {
                        info!("[NoRisk Launcher] Using dev server: {}", dev_server);
                        command.env("NORISK_DOMAIN", dev_server);
                    }
                }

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
        );

        // Process and add game arguments
        if let Some(arguments) = &piston_meta.arguments {
            let processed_args = game_args.process_arguments(&arguments.game);
            for arg in processed_args {
                command.arg(arg);
            }
        } else if let Some(processed_args) =
            self.process_old_arguments(params.old_minecraft_arguments, piston_meta)
        {
            for arg in processed_args {
                command.arg(arg);
            }
        }

        // Add resolution arguments if custom resolution is set
        if let Some(res) = &params.resolution {
            info!(
                "Appending custom resolution arguments: --width {} --height {}",
                res.width, res.height
            );
            command.arg("--width");
            command.arg(res.width.to_string());
            command.arg("--height");
            command.arg(res.height.to_string());
        }

        // Add Quick Play arguments if specified
        if let Some(world_name) = &params.quick_play_singleplayer {
            info!(
                "Adding quickPlaySingleplayer argument for world: {}",
                world_name
            );
            command.arg("--quickPlaySingleplayer");
            command.arg(world_name);
        } else if let Some(server_address) = &params.quick_play_multiplayer {
            info!(
                "Adding quickPlayMultiplayer argument for server: {}",
                server_address
            );
            command.arg("--quickPlayMultiplayer");
            command.arg(server_address);
        }

        // Add additional game arguments (from profile's extra_game_args)
        for arg in params.additional_game_args {
            command.arg(arg);
        }

        // Log the command before execution, with sensitive information redacted.
        let loggable_command_view = Self::create_loggable_command_string(&command);
        info!("Executing command: {}", loggable_command_view);

        let sandbox = match &profile {
            Some(p) => {
                let settings = p.settings.sandbox.apply(&state.config_manager.get_config().await.sandbox);
                let unknown = settings.mode == SandboxMode::UnknownMods
                    && has_unknown_mods(&state, p, &self.game_directory).await;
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
                sandbox_runtime::prepare(SandboxInput {
                    command: &command,
                    main_class: &params.main_class,
                    java_path: &self.java_path,
                    instance_path: &self.game_directory,
                    natives_path: natives_path.clone(),
                    account: self.credentials.as_ref().map(|c| (c.id, c.access_token.clone())),
                    settings: &sandbox,
                })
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
            Some(p) => p.effective_norisk_pack_id().await,
            None => None,
        };
        // Snapshot mod manifest (incl. disabled) for crash analysis.
        let crash_mods = match &profile {
            Some(p) => {
                crate::state::process_state::build_crash_mod_manifest(
                    p,
                    &state,
                    params.mod_resolution.as_ref(),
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
                    let image_url = resolve_profile_banner_path(
                        &p.banner,
                        params.profile_id,
                        &self.game_directory,
                    );
                    (
                        Some(p.loader.as_str().to_string()),
                        p.loader_version,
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

        remove_broken_jars(&self.game_directory.join(".fabric").join("processedMods")).await;

        // Clear latest.log before launch to avoid mixing logs from previous sessions
        let latest_log = self.game_directory.join("logs").join("latest.log");
        if latest_log.exists() {
            if let Err(e) = std::fs::remove_file(&latest_log) {
                log::warn!("Failed to clear latest.log before launch: {}", e);
            } else {
                log::info!("Cleared previous latest.log before launch");
            }
        }

        // Start the process using ProcessManager with additional metadata
        process_manager
            .start_process(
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
            )
            .await?;

        Ok(())
    }
}
