use crate::minecraft::downloads::accepted_missing_files::AcceptedMissingFiles;
use crate::config::{ProjectDirsExt, LAUNCHER_DIRECTORY};
use crate::error::{AppError, Result};
use crate::minecraft::launch::game_start::GameStart;
use crate::minecraft::launch::sandbox_runtime::GameCommand;
use crate::minecraft::launch::unpack_turn::{hold_until_unpacked, UnpackTurn, UnpackTurns, MAX_UNPACK_TIME};
use crate::minecraft::downloads::mod_resolver::{
    ModOutcome, ModResolutionReport, ModResolutionStatus,
};
use crate::state::event_state::{
    publish_process_exit, EventPayload, EventType, MinecraftProcessExitedPayload,
};
use crate::minecraft::downloads::check_files_again_on_next_start;
use crate::state::{self, post_init::PostInitializationHandler, State};
use crate::utils::crash_reports::report_of_game;
use crate::utils::file_utils::read_file_content_lossy;
use crate::utils::log_archive::session_of_process;
use crate::utils::mod_cache_cleanup::check_unpacked_mods_again;
#[cfg(desktop)]
use crate::utils::quit_hold::SANDBOXED_GAMES;
use async_trait::async_trait;
use chrono::{DateTime, Utc};
use dashmap::{DashMap, Entry};
use log;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::future::Future;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;
use sysinfo::{CpuRefreshKind, Pid, ProcessesToUpdate, System};
use tokio::fs::{self as async_fs};
use tokio::sync::Mutex;
use tokio::sync::OnceCell;
use tokio::sync::RwLock;
use tokio::task::JoinHandle;
use tokio::time::{interval, Duration};
use uuid::Uuid;

const PROCESSES_FILENAME: &str = "processes.json";
const START_SLACK_SECS: i64 = 60;

pub struct ProcessManager {
    app_handle: Arc<tauri::AppHandle>,
    processes: Arc<RwLock<HashMap<Uuid, Process>>>,
    processes_file_path: PathBuf,
    save_lock: Mutex<()>,
    loaded: OnceCell<()>,
    launching_processes: Arc<DashMap<Uuid, JoinHandle<()>>>,
    pub unpack_turns: UnpackTurns,
    pub accepted_missing_files: AcceptedMissingFiles,

    crash_report_contents: Arc<DashMap<Uuid, String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProcessMetadata {
    pub id: Uuid,
    pub profile_id: Uuid,
    pub start_time: DateTime<Utc>,
    pub state: ProcessState,
    pub pid: u32,
    pub account_uuid: Option<String>,
    pub account_name: Option<String>,
    pub minecraft_version: Option<String>,
    pub modloader: Option<String>,
    pub modloader_version: Option<String>,
    pub norisk_pack: Option<String>,
    pub profile_name: Option<String>,
    pub profile_image_url: Option<String>,
    pub post_exit_hook: Option<String>,
    pub memory_max_mb: u32,
    #[serde(default)]
    pub log_session_id: Option<String>,
    #[serde(default)]
    pub mods: Vec<CrashModInfo>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub modpack: Option<CrashModpackInfo>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CrashModpackInfo {
    pub platform: String,
    pub project_id: String,
    pub version_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file_hash: Option<String>,
}

pub fn crash_modpack_info(
    profile: &crate::state::profile_state::Profile,
) -> Option<CrashModpackInfo> {
    use crate::state::profile_state::ModPackSource;
    let info = profile.modpack_info.as_ref()?;
    let (platform, project_id, version_id) = match &info.source {
        ModPackSource::Modrinth {
            project_id,
            version_id,
        } => ("modrinth", project_id.clone(), version_id.clone()),
        ModPackSource::CurseForge {
            project_id,
            file_id,
        } => ("curseforge", project_id.to_string(), file_id.to_string()),
    };
    Some(CrashModpackInfo {
        platform: platform.to_string(),
        project_id,
        version_id,
        file_hash: info.file_hash.clone(),
    })
}

/// Mod from the launch manifest (incl. disabled). Mirrors backend `CrashModInfo`. `norisk` = pack module.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CrashModInfo {
    pub id: String,
    pub name: Option<String>,
    pub version: Option<String>,
    pub source: Option<String>,
    pub enabled: bool,
    pub norisk: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resolution: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub in_launch_set: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub filename: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub overridden_by: Option<String>,
}

fn mod_source_kind(source: &crate::state::profile_state::ModSource) -> &'static str {
    use crate::state::profile_state::ModSource;
    match source {
        ModSource::Local { .. } => "local",
        ModSource::Url { .. } => "url",
        ModSource::Maven { .. } => "maven",
        ModSource::Embedded { .. } => "embedded",
        ModSource::Modrinth { .. } => "modrinth",
        ModSource::CurseForge { .. } => "curseforge",
    }
}

fn jar_stem(file: &str) -> Option<String> {
    let stem = file.trim_end_matches(".disabled").trim_end_matches(".jar");
    (!stem.is_empty()).then(|| stem.to_string())
}

fn custom_mod_id(m: &crate::state::profile_state::Mod) -> String {
    use crate::state::profile_state::ModSource;
    let file = m.file_name_override.clone().or_else(|| match &m.source {
        ModSource::Local { file_name } => Some(file_name.clone()),
        ModSource::Url { file_name, .. } => file_name.clone(),
        ModSource::Modrinth { file_name, .. } => Some(file_name.clone()),
        ModSource::CurseForge { file_name, .. } => Some(file_name.clone()),
        ModSource::Maven { coordinates, .. } => Some(coordinates.clone()),
        ModSource::Embedded { name } => Some(name.clone()),
    });
    file.as_deref()
        .and_then(jar_stem)
        .or_else(|| m.display_name.clone())
        .unwrap_or_else(|| m.id.to_string())
}

/// Snapshot custom, NoRisk-pack and sync-pack mods (incl. disabled) for the crash payload.
pub async fn build_crash_mod_manifest(
    profile: &crate::state::profile_state::Profile,
    state: &State,
    resolution: Option<&ModResolutionReport>,
) -> Vec<CrashModInfo> {
    use crate::state::profile_state::NoriskModIdentifier;
    let mut out: Vec<CrashModInfo> = Vec::new();

    let loader_key = profile.loader.as_str();
    let report = resolution.filter(|r| r.matches(&profile.game_version, loader_key));

    fn apply(info: &mut CrashModInfo, outcome: Option<&ModOutcome>) {
        let Some(outcome) = outcome else { return };
        info.resolution = Some(outcome.status.as_wire().to_string());
        info.in_launch_set = outcome.status.in_launch_set();
        info.filename = outcome.filename.clone();
        info.overridden_by = outcome.overridden_by.clone();
        if info.version.is_none() {
            info.version = outcome.version.clone();
        }
    }

    for m in &profile.mods {
        let mut info = CrashModInfo {
            id: custom_mod_id(m),
            name: m.display_name.clone(),
            version: m.version.clone(),
            source: Some(mod_source_kind(&m.source).to_string()),
            enabled: m.enabled,
            norisk: false,
            ..Default::default()
        };
        apply(&mut info, report.and_then(|r| r.profile_mod(&m.id)));
        out.push(info);
    }

    if let Some(pack_id) = profile.effective_norisk_pack_id().await {
        let config = state.norisk_pack_manager.get_config().await;
        // the resolver saw no pack at all, so nothing from it reached the loader
        let pack_failed = report
            .filter(|r| r.pack_resolve_failed())
            .map(|_| ModOutcome::skipped(ModResolutionStatus::PackResolveFailed));
        match config.get_resolved_pack_definition(&pack_id) {
            Ok(def) => {
                for entry in &def.mods {
                    if !entry
                        .compatibility
                        .get(&profile.game_version)
                        .is_some_and(|l| l.contains_key(loader_key))
                    {
                        continue;
                    }
                    let identifier = NoriskModIdentifier {
                        pack_id: pack_id.clone(),
                        mod_id: entry.id.clone(),
                        game_version: profile.game_version.clone(),
                        loader: profile.loader.clone(),
                    };
                    let mut info = CrashModInfo {
                        id: entry.id.clone(),
                        name: entry.display_name.clone(),
                        version: None,
                        source: Some("norisk".to_string()),
                        enabled: !profile.disabled_norisk_mods_detailed.contains(&identifier),
                        norisk: true,
                        ..Default::default()
                    };
                    let outcome = pack_failed
                        .as_ref()
                        .or_else(|| report.and_then(|r| r.pack_mod(&entry.id)));
                    apply(&mut info, outcome);
                    out.push(info);
                }
            }
            Err(e) => log::warn!(
                "[CrashManifest] Could not resolve pack '{}' for crash manifest: {}",
                pack_id,
                e
            ),
        }
    }

    match crate::sync::profile_mods::load_for_profile(state, profile).await {
        Ok(sync_mods) => {
            for entry in sync_mods {
                let mut info = CrashModInfo {
                    id: entry
                        .filename
                        .as_deref()
                        .and_then(jar_stem)
                        .unwrap_or_else(|| entry.display_name.clone()),
                    name: Some(entry.display_name.clone()),
                    version: entry.version_name.clone(),
                    source: Some("sync_pack".to_string()),
                    enabled: entry.is_switched_on(),
                    norisk: false,
                    ..Default::default()
                };
                apply(
                    &mut info,
                    entry.mod_id.and_then(|id| report.and_then(|r| r.profile_mod(&id))),
                );
                out.push(info);
            }
        }
        Err(e) => log::warn!("[CrashManifest] Could not list sync pack mods: {}", e),
    }

    match crate::utils::local_mods::switched_on(profile.id).await {
        Ok(mods) => {
            let unlisted = unlisted_local_mods(mods, &out);
            out.extend(unlisted);
        }
        Err(e) => log::warn!("[CrashManifest] Could not list local mods: {}", e),
    }

    out
}

pub fn unlisted_local_mods(mods: Vec<crate::utils::local_mods::LocalMod>, listed: &[CrashModInfo]) -> Vec<CrashModInfo> {
    let is_listed = |file: &str| {
        listed.iter().filter(|m| m.enabled).any(|m| {
            m.filename.as_deref().is_some_and(|name| name.eq_ignore_ascii_case(file))
                || jar_stem(file).is_some_and(|stem| m.id.eq_ignore_ascii_case(&stem))
        })
    };
    mods.into_iter()
        .filter(|m| !is_listed(&m.file_name))
        .flat_map(|m| {
            m.ids.into_iter().map(move |id| CrashModInfo {
                name: Some(id.clone()),
                id,
                source: Some("local".to_string()),
                enabled: true,
                filename: Some(m.file_name.clone()),
                ..Default::default()
            })
        })
        .collect()
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum ProcessState {
    Starting,
    Running,
    Stopping,
    Stopped,
    Crashed(String),
}

#[derive(Debug)]
struct Process {
    metadata: ProcessMetadata,
}

pub fn started_with_game(launched_at: DateTime<Utc>, process_started_secs: u64) -> bool {
    process_started_secs != 0
        && process_started_secs as i64 <= launched_at.timestamp() + START_SLACK_SECS
}

fn find_game(sys: &System, pid: u32, launched_at: DateTime<Utc>) -> Option<&sysinfo::Process> {
    let process = sys.process(Pid::from_u32(pid))?;
    if started_with_game(launched_at, process.start_time()) {
        return Some(process);
    }
    log::warn!("PID {} now belongs to another program, the game from {} is gone.", pid, launched_at);
    None
}

impl ProcessManager {
    pub async fn new(
        processes_file_path: PathBuf,
        app_handle: Arc<tauri::AppHandle>,
    ) -> Result<Self> {
        log::info!(
            "Initializing ProcessManager with state file: {:?}",
            processes_file_path
        );
        let processes = Arc::new(RwLock::new(HashMap::new()));
        let save_lock = Mutex::new(());
        let launching_processes = Arc::new(DashMap::new());
        let crash_report_contents = Arc::new(DashMap::new());

        Ok(Self {
            app_handle: Arc::clone(&app_handle),
            processes,
            processes_file_path,
            save_lock,
            loaded: OnceCell::new(),
            launching_processes,
            unpack_turns: UnpackTurns::default(),
            accepted_missing_files: AcceptedMissingFiles::default(),
            crash_report_contents,
        })
    }

    async fn ensure_loaded(&self) -> Result<()> {
        self.loaded.get_or_try_init(|| self.load_processes()).await?;
        Ok(())
    }

    async fn load_processes(&self) -> Result<()> {
        let file_path = &self.processes_file_path;
        if !file_path.exists() {
            log::info!(
                "Processes file not found ('{:?}'), starting fresh.",
                file_path
            );
            return Ok(());
        }
        log::trace!("Loading processes metadata from '{:?}'...", file_path);
        let json_content = read_file_content_lossy(file_path).await?;

        match serde_json::from_str::<Vec<ProcessMetadata>>(&json_content) {
            Ok(loaded_metadata) => {
                log::info!(
                    "Successfully deserialized {} process metadata entries.",
                    loaded_metadata.len()
                );
                let mut sys = System::new();
                let pids_to_refresh: Vec<Pid> = loaded_metadata
                    .iter()
                    .map(|meta| Pid::from(meta.pid as usize))
                    .collect();
                sys.refresh_processes(ProcessesToUpdate::Some(&pids_to_refresh), false);

                let mut loaded_count = 0;
                let mut processes_map_writer = self.processes.write().await; // Eine Schreibsperre für die Map
                                                                             // Kein globales State-Objekt hier direkt holen, da wir im &self Kontext sind.
                                                                             // Stattdessen app_handle verwenden oder für ProfileManager den State übergeben.

                for mut metadata in loaded_metadata {
                    if find_game(&sys, metadata.pid, metadata.start_time).is_some() {
                        if metadata.state == ProcessState::Starting
                            || metadata.state == ProcessState::Stopping
                        {
                            log::warn!(
                                "Process {} (PID: {}) was in state {:?}, assuming Running on load.",
                                metadata.id,
                                metadata.pid,
                                metadata.state
                            );
                            metadata.state = ProcessState::Running;
                        }
                        log::info!(
                            "Loading running process {} (PID: {}) metadata.",
                            metadata.id,
                            metadata.pid
                        );
                        let process_entry = Process {
                            metadata: metadata.clone(), // metadata hier klonen
                        };
                        processes_map_writer.insert(process_entry.metadata.id, process_entry);
                        log::debug!(
                            "Process {} metadata inserted into processes_map_writer.",
                            metadata.id
                        );

                        loaded_count += 1;
                    } else {
                        log::warn!(
                            "Ignoring stale process entry {} (PID: {}): Process not found.",
                            metadata.id,
                            metadata.pid
                        );
                    }
                }
                log::info!(
                    "Created {} active Process entries from loaded metadata.",
                    loaded_count
                );
            }
            Err(e) => {
                log::error!(
                    "Failed to deserialize processes metadata from '{:?}': {}. Starting fresh.",
                    file_path,
                    e
                );
            }
        }
        Ok(())
    }

    async fn save_processes(&self) -> Result<()> {
        let _guard = self.save_lock.lock().await;
        log::debug!("Acquired save lock, proceeding to save processes...");

        if let Some(parent_dir) = self.processes_file_path.parent() {
            if !parent_dir.exists() {
                async_fs::create_dir_all(parent_dir)
                    .await
                    .map_err(AppError::Io)?;
                log::info!("Created directory for processes file: {:?}", parent_dir);
            }
        }

        let processes_map = self.processes.read().await;
        let metadata_list: Vec<ProcessMetadata> = processes_map
            .values()
            .map(|entry| entry.metadata.clone())
            .collect();
        drop(processes_map);

        let json_content = serde_json::to_string_pretty(&metadata_list).map_err(|e| {
            AppError::Other(format!("Failed to serialize processes metadata: {}", e))
        })?;

        async_fs::write(&self.processes_file_path, json_content)
            .await
            .map_err(AppError::Io)?;

        log::info!(
            "Successfully saved {} process metadata entries to '{:?}'.",
            metadata_list.len(),
            &self.processes_file_path
        );

        Ok(())
    }



    pub async fn start_process(
        &self,
        profile_id: Uuid,
        mut command: GameCommand,
        account_uuid: Option<String>,
        account_name: Option<String>,
        minecraft_version: Option<String>,
        modloader: Option<String>,
        modloader_version: Option<String>,
        norisk_pack: Option<String>,
        profile_name: Option<String>,
        profile_image_url: Option<String>,
        post_exit_hook: Option<String>,
        memory_max_mb: u32,
        mods: Vec<CrashModInfo>,
        modpack: Option<CrashModpackInfo>,
        unpack_turn: Option<UnpackTurn>,
    ) -> Result<Uuid> {
        log::info!("Attempting to start process for profile {}", profile_id);

        #[cfg(windows)]
        if let GameCommand::Native(command) = &mut command {
            use std::os::windows::process::CommandExt;
            const DETACHED_PROCESS: u32 = 0x00000008;
            const CREATE_NEW_PROCESS_GROUP: u32 = 0x00000200;
            log::debug!(
                "Applying DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP for Windows detachment."
            );
            command.creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP);
        }

        let process_id = Uuid::new_v4();
        let session_start = Utc::now();

        let mut log_session_id: Option<String> = None;
        let mut game_log: Option<PathBuf> = None;
        let mut log_writer_handle: Option<
            Arc<Mutex<crate::utils::bounded_log_writer::BoundedLogWriter>>,
        > = None;
        {
            let session = crate::utils::log_archive::SessionInfo {
                process_id,
                profile_id,
                profile_name: profile_name.as_deref(),
                minecraft_version: minecraft_version.as_deref(),
                modloader: modloader.as_deref(),
                modloader_version: modloader_version.as_deref(),
                norisk_pack: norisk_pack.as_deref(),
                account_name: account_name.as_deref(),
                start_time: session_start,
                mods: &mods,
            };
            match crate::utils::log_archive::create_session(&session) {
                Ok((session_id, log_path)) => {
                    match crate::utils::bounded_log_writer::BoundedLogWriter::create(
                        log_path.clone(),
                    )
                    .await
                    {
                        Ok(writer) => {
                            if let GameCommand::Native(command) = &mut command {
                                command.stdout(std::process::Stdio::piped());
                                command.stderr(std::process::Stdio::piped());
                            }
                            log_session_id = Some(session_id);
                            log_writer_handle = Some(Arc::new(Mutex::new(writer)));
                            log::info!(
                                "Capturing game stdout/stderr to {:?} (capped at {} MB, rotates to .N.gz)",
                                log_path,
                                crate::utils::bounded_log_writer::MAX_LOG_BYTES / (1024 * 1024)
                            );
                            game_log = Some(log_path);
                        }
                        Err(e) => log::warn!(
                            "Could not open {:?} for bounded stdout/stderr capture: {}",
                            log_path,
                            e
                        ),
                    }
                }
                Err(e) => log::warn!("Could not create log session dir: {}", e),
            }
        }

        let spawned_at = Instant::now();
        let mut child = command.spawn().await.inspect_err(|e| {
            log::error!("Failed to spawn the game process: {}", e);
        })?;

        let pid = child.id().ok_or_else(|| {
            log::error!("Failed to get PID immediately after spawning process.");
            AppError::ProcessSpawnFailed("Could not get PID".to_string())
        })?;

        let (stdout, stderr) = child.take_output();
        let game_start = GameStart::new(pid, spawned_at);
        for (pipe, tag, game_start) in [(stdout, "stdout", Some(game_start)), (stderr, "stderr", None)] {
            let Some(mut pipe) = pipe else { continue };
            let writer = log_writer_handle.clone();
            tokio::spawn(async move {
                match writer {
                    Some(writer) => crate::utils::bounded_log_writer::forward_pipe(pipe, writer, tag, game_start).await,
                    None => {
                        tokio::io::copy(&mut pipe, &mut tokio::io::sink()).await.ok();
                    }
                }
            });
        }

        let unpacking = unpack_turn
            .zip(game_log)
            .map(|(turn, game_log)| tokio::spawn(hold_until_unpacked(turn, game_log, MAX_UNPACK_TIME)));

        let metadata = ProcessMetadata {
            id: process_id,
            profile_id,
            start_time: session_start,
            state: ProcessState::Running,
            pid,
            account_uuid,
            account_name,
            minecraft_version,
            modloader,
            modloader_version,
            norisk_pack,
            profile_name: profile_name.clone(),
            profile_image_url,
            post_exit_hook,
            memory_max_mb,
            log_session_id,
            mods,
            modpack,
        };

        log::info!(
            "Process spawned successfully. ID: {}, PID: {}",
            process_id,
            pid
        );

        let process_entry = Process {
            metadata: metadata.clone(),
        };

        {
            let mut processes_map = self.processes.write().await;
            processes_map.insert(process_id, process_entry);
        }

        // --- BEGIN Discord State Update ---
        match State::get().await {
            Ok(state) => {
                log::debug!(
                    "Notifying Discord manager about game process {} start.",
                    process_id
                );
                #[cfg(desktop)]
                state.discord_manager.notify_game_start(process_id, metadata.profile_name.clone(), metadata.minecraft_version.clone()).await;
            }
            Err(e) => {
                log::error!("Failed to get global state to update Discord timestamp for process {}: {}. Discord state might be incorrect.", process_id, e);
                // Continue execution, Discord state update is not critical for process start
            }
        }
        // --- END Discord State Update ---

        #[cfg(desktop)]
        if let Ok(state) = State::get().await {
            let clips = state.config_manager.get_config().await.clips;
            if clips.enabled {
                log::debug!("Attaching the capture engine to game process {} (pid {})", process_id, pid);
                if let Err(e) = state
                    .capture_supervisor
                    .attach_game(pid, "Minecraft".to_string())
                {
                    log::warn!("Could not attach the capture engine: {}", e);
                }
            }
        }

        if let Err(e) = self.save_processes().await {
            log::error!(
                "Failed to save processes state immediately after starting {}: {}",
                process_id,
                e
            );
        }

        // Hide main window if configured to do so
        #[cfg(desktop)]
        if let Ok(global_state) = State::get().await {
            let launcher_config = global_state.config_manager.get_config().await;
            if launcher_config.hide_on_process_start {
                log::info!("Hiding main window as configured (hide_on_process_start = true)");
                if let Some(main_window) = crate::utils::main_window::window(&self.app_handle) {
                    if let Err(e) = main_window.hide() {
                        log::error!("Failed to hide main window: {}", e);
                    } else {
                        log::info!("Successfully hid main window");
                    }
                } else {
                    log::warn!("Main window not found, could not hide it");
                }
            } else {
                log::debug!("Main window hiding disabled (hide_on_process_start = false)");
            }
        } else {
            log::error!("Could not get global state to check hide_on_process_start setting");
        }

        #[cfg(desktop)]

        self.schedule_auto_open_log_window(process_id);

        let processes_arc_clone = Arc::clone(&self.processes);
        let app_handle_clone_for_monitor = Arc::clone(&self.app_handle);

        tokio::spawn(async move {
            let state_for_monitor_res = State::get().await;

            log::info!(
                "Monitor task started for process {} (PID: {})",
                process_id,
                pid
            );

            let exit_status_res = child.wait().await;
            if let Some(unpacking) = unpacking {
                unpacking.abort();
            }

            let exit_code: Option<i32> = match exit_status_res {
                Ok(code) => {
                    log::info!(
                        "Process {} (PID: {}) exited with code: {:?}",
                        process_id,
                        pid,
                        code
                    );
                    code
                }
                Err(e) => {
                    log::error!(
                        "Failed to wait for process {} (PID: {}): {}",
                        process_id,
                        pid,
                        e
                    );
                    None
                }
            };

            let mut success: bool = exit_code == Some(0);

            let was_intentionally_stopped = {
                let processes_map = processes_arc_clone.read().await;
                if let Some(process_entry) = processes_map.get(&process_id) {
                    process_entry.metadata.state == ProcessState::Stopping
                } else {
                    false
                }
            };

            if was_intentionally_stopped {
                log::info!(
                    "Process {} was intentionally stopped. Marking exit as success.",
                    process_id
                );
                success = true;
            }
            if !success {
                check_files_again_on_next_start().await;
                if let Ok(state) = &state_for_monitor_res {
                    if let Ok(folder) = state.profile_manager.get_profile_instance_path(profile_id).await {
                        check_unpacked_mods_again(&folder).await;
                    }
                }
            }

            let exiting_process_metadata_clone: Option<ProcessMetadata> = {
                let processes_map_reader = processes_arc_clone.read().await;
                processes_map_reader
                    .get(&process_id)
                    .map(|p_entry| p_entry.metadata.clone())
            };

            // Accumulate playtime on the profile. `last_played` is already set at launch-time;
            // here we add the session duration to the running total so the Hero stat reflects
            // cumulative minutes across launches.
            if let Some(metadata) = &exiting_process_metadata_clone {
                let elapsed = chrono::Utc::now().signed_duration_since(metadata.start_time);
                let secs = elapsed.num_seconds().max(0) as u64;
                if secs > 0 {
                    if let Ok(state) = &state_for_monitor_res {
                        match state
                            .profile_manager
                            .add_playtime(metadata.profile_id, secs)
                            .await
                        {
                            Ok(()) => log::info!(
                                "Added {}s of playtime to profile {}",
                                secs,
                                metadata.profile_id
                            ),
                            Err(e) => log::warn!(
                                "Failed to persist playtime (+{}s) for profile {}: {}",
                                secs,
                                metadata.profile_id,
                                e
                            ),
                        }
                    }
                }
            }

            if let Some(metadata) = &exiting_process_metadata_clone {
                match crate::sync::engine::SyncEngine::write_back_after_exit(metadata.profile_id)
                    .await
                {
                    Ok(report) => {
                        for warning in &report.warnings {
                            log::warn!("[Sync Packs] {}", warning);
                        }
                        if report.changed_targets() > 0 {
                            log::info!(
                                "Sync packs wrote back {} target(s) for profile {}",
                                report.changed_targets(),
                                metadata.profile_id
                            );
                        }
                    }
                    Err(e) => log::warn!(
                        "Sync pack write back failed for profile {}: {}",
                        metadata.profile_id,
                        e
                    ),
                }
            }

            if let Some(metadata) = &exiting_process_metadata_clone {
                if let Some(session_id) = &metadata.log_session_id {
                    crate::utils::log_archive::finalize_game_session(
                        session_id,
                        exit_code,
                        success,
                    )
                    .await;
                }
            }

            // Try to get crash content if it was processed very fast. No extensive polling here.
            let crash_content_for_payload: Option<String> = {
                if let Ok(state) = &state_for_monitor_res {
                    state
                        .process_manager
                        .crash_report_contents
                        .remove(&process_id)
                        .map(|(_, text)| text)
                } else {
                    log::error!("Monitor task for process {} could not get state to attempt retrieving crash report.", process_id);
                    None
                }
            };

            log::debug!(
                "[EXIT-DBG] process={} exit_code={:?} success={} intentional_stop={} has_crash_report={}",
                process_id,
                exit_code,
                success,
                was_intentionally_stopped,
                crash_content_for_payload.is_some()
            );

            // Event an UI senden
            if let Ok(state) = &state_for_monitor_res {
                // Re-access state for this block, or ensure it's still valid
                let specific_payload = MinecraftProcessExitedPayload {
                    profile_id,
                    process_id,
                    exit_code,
                    success,
                    was_intentionally_stopped,
                    process_metadata: exiting_process_metadata_clone,
                    crash_report_content: crash_content_for_payload,
                };
                publish_process_exit(&specific_payload);
                let specific_payload_json = serde_json::to_string(&specific_payload)
                    .unwrap_or_else(|e| {
                        log::error!(
                            "Failed to serialize MinecraftProcessExitedPayload for {}: {}",
                            process_id,
                            e
                        );
                        format!(
                            "Failed to serialize MinecraftProcessExitedPayload for {}: {}",
                            process_id, e
                        )
                    });
                let generic_payload = EventPayload {
                    event_id: Uuid::new_v4(),
                    event_type: EventType::MinecraftProcessExited,
                    target_id: Some(process_id),
                    message: specific_payload_json,
                    progress: None,
                    error: if success {
                        None
                    } else {
                        Some(format!(
                            "Process exited with code {:?}. Intentionally stopped: {}",
                            exit_code.unwrap_or(-1),
                            was_intentionally_stopped
                        ))
                    },
                };
                if let Err(e) = state.event_state.emit(generic_payload).await {
                    log::error!(
                        "Failed to emit MinecraftProcessExited event for process {}: {}",
                        process_id,
                        e
                    );
                }
            } else {
                log::error!(
                    "Monitor task for process {} failed to get global state to emit exit event.",
                    process_id
                );
            }

            #[cfg(desktop)]
            if let Ok(global_state) = State::get().await {
                if global_state.config_manager.get_config().await.clips.enabled
                    && global_state.capture_supervisor.attached() == Some(pid)
                {
                    let _ = global_state
                        .capture_supervisor
                        .send(norisk_ipc::LauncherToCapture::DetachWindow);
                }
            }

            // Show main window again if it was hidden (hide_on_process_start setting)
            #[cfg(desktop)]
            if let Ok(global_state) = State::get().await {
                let launcher_config = global_state.config_manager.get_config().await;
                if launcher_config.hide_on_process_start && !SANDBOXED_GAMES.is_quitting() {
                    log::info!("Showing main window after process exit (hide_on_process_start = true)");
                    crate::utils::main_window::show(&app_handle_clone_for_monitor);
                }
            }

            // Remove process from map
            log::info!(
                "Removing process entry {} from processes map post-exit.",
                process_id
            );
            let mut processes_map_writer_monitor = processes_arc_clone.write().await;
            let removed_process = processes_map_writer_monitor.remove(&process_id);
            drop(processes_map_writer_monitor);

            if removed_process.is_none() {
                log::warn!(
                    "Process entry {} was already removed before final monitor task cleanup.",
                    process_id
                );
            }

            if let Ok(state) = state_for_monitor_res {
                if let Err(e) = state.process_manager.save_processes().await {
                    log::error!("Monitor task for process {} failed to save processes state after removal: {}. In-memory map updated, but persistence failed.", process_id, e);
                } else {
                    log::info!(
                        "Successfully saved processes state after removing {} via monitor task.",
                        process_id
                    );
                }

                // Execute post-exit hook if process was successful
                Self::execute_post_exit_hook_if_needed(
                    success,
                    &state,
                    process_id,
                    &removed_process,
                )
                .await;

                // Notify Discord that game has stopped
                #[cfg(desktop)]
                state.discord_manager.notify_game_stop(process_id).await;
            } else {
                log::error!("Monitor task for process {} could not get state to save processes.", process_id);
            }

            log::debug!("Monitor task finished for process {}", process_id);
        });

        Ok(process_id)
    }

    pub async fn stop_process(&self, process_id: Uuid) -> Result<()> {
        log::info!("Attempting to stop process {}", process_id);

        let mut kill_successful = false;
        let pid_for_error: u32;

        let mut processes_map = self.processes.write().await;

        if let Some(process) = processes_map.get_mut(&process_id) {
            pid_for_error = process.metadata.pid;
            process.metadata.state = ProcessState::Stopping;

            let pid_to_kill = process.metadata.pid;
            log::info!(
                "Attempting to kill process {} via PID {}",
                process_id,
                pid_to_kill
            );
            let mut sys = System::new();
            let pid_to_refresh = Pid::from(pid_to_kill as usize);
            sys.refresh_processes(ProcessesToUpdate::Some(&[pid_to_refresh]), false);

            if let Some(sys_process) = find_game(&sys, pid_to_kill, process.metadata.start_time) {
                if sys_process.kill() {
                    log::info!("Kill signal sent successfully to PID {}.", pid_to_kill);
                    kill_successful = true;
                } else {
                    log::error!("Failed to send kill signal to PID {}.", pid_to_kill);
                }
            } else {
                log::warn!(
                    "Process with PID {} not found by sysinfo during stop attempt. Assuming already stopped.",
                    pid_to_kill
                );
                kill_successful = true;
            }
        } else {
            drop(processes_map);
            log::warn!("Process {} not found in manager for stopping.", process_id);
            return Err(AppError::ProcessNotFound(process_id));
        }

        drop(processes_map);

        if let Err(e) = self.save_processes().await {
            log::error!(
                "Failed to save processes state after initiating stop for {}: {}",
                process_id,
                e
            );
        }

        if kill_successful {
            Ok(())
        } else {
            Err(AppError::ProcessKillFailed(pid_for_error))
        }
    }

    pub async fn get_process_metadata(&self, process_id: Uuid) -> Option<ProcessMetadata> {
        let processes_map = self.processes.read().await;
        processes_map
            .get(&process_id)
            .map(|entry| entry.metadata.clone())
    }

    pub async fn list_processes(&self) -> Vec<ProcessMetadata> {
        let processes_map = self.processes.read().await;
        processes_map
            .values()
            .map(|entry| entry.metadata.clone())
            .collect()
    }

    pub async fn is_game_active(&self) -> bool {
        let is_launching = self.launching_processes.iter().any(|launch| !launch.is_finished());
        is_launching || !self.processes.read().await.is_empty()
    }

    pub async fn is_version_running(&self, minecraft_version: &str) -> bool {
        if let Err(e) = self.ensure_loaded().await {
            log::warn!("Could not load the running games: {}", e);
            return true;
        }
        self.processes
            .read()
            .await
            .values()
            .any(|process| process.metadata.minecraft_version.as_deref().is_none_or(|version| version == minecraft_version))
    }

    pub async fn is_account_in_game(&self, account_id: Uuid) -> bool {
        if let Err(e) = self.ensure_loaded().await {
            log::warn!("Could not load the running games: {}", e);
        }
        let account_id = account_id.to_string();
        self.processes
            .read()
            .await
            .values()
            .any(|process| process.metadata.account_uuid.as_ref() == Some(&account_id))
    }

    async fn periodic_process_check(
        _app_handle: Arc<tauri::AppHandle>,
        processes_arc: Arc<RwLock<HashMap<Uuid, Process>>>,
    ) {
        let mut interval = interval(Duration::from_secs(10));
        log::trace!("Starting periodic process checker task.");

        loop {
            interval.tick().await;
            log::trace!("Running periodic process check...");

            let mut pids_to_check_in_map: Vec<(Uuid, u32, DateTime<Utc>)> = Vec::new();
            {
                let processes_map_reader = processes_arc.read().await;
                if processes_map_reader.is_empty() {
                    log::trace!("No managed processes to check, skipping process poll.");
                } else {
                    pids_to_check_in_map = processes_map_reader
                        .iter()
                        .map(|(id, process)| (*id, process.metadata.pid, process.metadata.start_time))
                        .collect();
                }
            }

            let global_state_res = State::get().await;
            if global_state_res.is_err() {
                log::error!("Periodic check: Failed to get global state. Cannot save state. Retrying next cycle.");
                continue;
            }
            let global_state = global_state_res.unwrap();

            let mut dead_process_ids_from_map: Vec<Uuid> = Vec::new();
            if !pids_to_check_in_map.is_empty() {
                let mut sys = System::new();
                let pids_to_refresh: Vec<Pid> = pids_to_check_in_map
                    .iter()
                    .map(|(_, pid, _)| Pid::from_u32(*pid))
                    .collect();
                sys.refresh_processes(ProcessesToUpdate::Some(&pids_to_refresh), false);

                for (id, pid, launched_at) in pids_to_check_in_map {
                    if find_game(&sys, pid, launched_at).is_none() {
                        log::warn!("Periodic check found managed process {} (PID: {}) no longer running. Marking for removal.", id, pid);
                        dead_process_ids_from_map.push(id);
                    }
                }
            }

            if !dead_process_ids_from_map.is_empty() {
                log::warn!(
                    "Periodic check removing {} stale process entries from map: {:?}",
                    dead_process_ids_from_map.len(),
                    dead_process_ids_from_map
                );
                let mut processes_map_writer = processes_arc.write().await;
                for id in &dead_process_ids_from_map {
                    processes_map_writer.remove(id);
                }
                drop(processes_map_writer);
                // Speichere Änderungen an der Prozessliste
                if let Err(e) = global_state.process_manager.save_processes().await {
                    log::error!(
                        "Periodic check: Failed to save processes after removing stale entries: {}",
                        e
                    );
                }
            }

        }
    }

    /// Periodically collects CPU and memory metrics for running processes.
    /// Emits ProcessMetricsUpdate events to the frontend.
    async fn periodic_metrics_collector(processes_arc: Arc<RwLock<HashMap<Uuid, Process>>>) {
        let mut interval = interval(Duration::from_secs(2)); // Collect metrics every 2 seconds
        log::trace!("Starting periodic metrics collector task.");

        let mut sys = System::new();
        sys.refresh_cpu_list(CpuRefreshKind::nothing());

        // Get number of CPU cores for normalizing CPU usage (sysinfo reports per-core %)
        let num_cpus = sys.cpus().len().max(1) as f32;
        log::info!("Metrics collector: Detected {} CPU cores for normalization", num_cpus);

        loop {
            interval.tick().await;
            log::trace!("Running periodic metrics collection...");

            let app_state_res = state::State::get().await;
            let app_state = match app_state_res {
                Ok(state) => state,
                Err(e) => {
                    log::error!(
                        "Metrics collector failed to get global state: {}. Skipping cycle.",
                        e
                    );
                    continue;
                }
            };

            let processes_map_reader = processes_arc.read().await;
            if processes_map_reader.is_empty() {
                log::trace!("No processes to collect metrics for.");
                drop(processes_map_reader);
                continue;
            }

            // Collect PIDs of running processes
            let running_processes: Vec<(Uuid, u32)> = processes_map_reader
                .iter()
                .filter(|(_, process_entry)| {
                    process_entry.metadata.state == ProcessState::Running
                })
                .map(|(id, process_entry)| (*id, process_entry.metadata.pid))
                .collect();

            drop(processes_map_reader);

            if running_processes.is_empty() {
                log::trace!("No running processes to collect metrics for.");
                continue;
            }

            // Refresh process information for the PIDs we're interested in
            let pids_to_refresh: Vec<Pid> = running_processes
                .iter()
                .map(|(_, pid)| Pid::from(*pid as usize))
                .collect();

            sys.refresh_processes(ProcessesToUpdate::Some(&pids_to_refresh), true);

            // Collect and emit metrics for each process
            for (process_id, pid) in running_processes {
                let sysinfo_pid = Pid::from(pid as usize);
                if let Some(process_info) = sys.process(sysinfo_pid) {
                    let memory_bytes = process_info.memory();
                    // Normalize CPU usage: sysinfo reports per-core %, so divide by num cores
                    // e.g., 400% on 4 cores = 100% normalized
                    let raw_cpu = process_info.cpu_usage();
                    let cpu_percent = (raw_cpu / num_cpus).min(100.0);

                    let metrics_payload = crate::state::event_state::ProcessMetricsPayload {
                        process_id,
                        memory_bytes,
                        cpu_percent,
                        timestamp: Utc::now(),
                    };

                    let event_payload = EventPayload {
                        event_id: Uuid::new_v4(),
                        event_type: EventType::ProcessMetricsUpdate,
                        target_id: Some(process_id),
                        message: serde_json::to_string(&metrics_payload).unwrap_or_else(|e| {
                            log::error!(
                                "Failed to serialize ProcessMetricsPayload for {}: {}",
                                process_id,
                                e
                            );
                            String::from("{ \"error\": \"serialization failed\" }")
                        }),
                        progress: None,
                        error: None,
                    };

                    if let Err(e) = app_state.event_state.emit(event_payload).await {
                        log::error!(
                            "Failed to emit ProcessMetricsUpdate for process {}: {}",
                            process_id,
                            e
                        );
                    } else {
                        log::trace!(
                            "Emitted metrics for process {}: memory={}MB, cpu={:.1}%",
                            process_id,
                            memory_bytes / (1024 * 1024),
                            cpu_percent
                        );
                    }
                } else {
                    log::warn!(
                        "Process {} (PID {}) not found in system for metrics collection",
                        process_id,
                        pid
                    );
                }
            }
        }
    }

    /// Fetches the latest crash report for a given profile.
    /// Uses profile_id to locate the crash-reports directory (since process might be removed from map).
    /// If process_id is provided, emits events and stores content for that process.
    /// If process_start_time is provided, only considers crash reports created after that time.
    pub async fn fetch_latest_crash_report(&self, profile_id: Uuid, process_id: Option<Uuid>, process_start_time: Option<DateTime<Utc>>) -> Result<Option<String>> {
        log::info!("Manually fetching latest crash report for profile {} (process {:?}, start_time {:?})", profile_id, process_id, process_start_time);
        
        // 1. Get crash-reports directory path using profile_id
        let app_state = state::State::get().await?;
        let instance_path = app_state.profile_manager.get_profile_instance_path(profile_id).await?;
        let crash_reports_dir = instance_path.join("crash-reports");
        
        if !crash_reports_dir.exists() {
            log::info!("Crash reports directory does not exist for profile {}", profile_id);
            return Ok(None);
        }
        
        // 2. Find the latest crash-*.txt file by modification time
        let mut crash_files: Vec<(std::time::SystemTime, PathBuf)> = Vec::new();
        
        let mut entries = async_fs::read_dir(&crash_reports_dir).await.map_err(AppError::Io)?;
        while let Some(entry) = entries.next_entry().await.map_err(AppError::Io)? {
            let path = entry.path();
            if path.is_file() {
                if let Some(file_name) = path.file_name() {
                    let name_str = file_name.to_string_lossy();
                    if name_str.starts_with("crash-") && name_str.ends_with(".txt") {
                        if let Ok(metadata) = async_fs::metadata(&path).await {
                            if let Ok(modified) = metadata.modified() {
                                // Skip crash reports that are older than the process start time
                                if let Some(start_time) = process_start_time {
                                    let start_system_time: std::time::SystemTime = start_time.into();
                                    if modified < start_system_time {
                                        log::debug!("Skipping crash report {:?} - created before process start time", path);
                                        continue;
                                    }
                                }
                                crash_files.push((modified, path.clone()));
                            }
                        }
                    }
                }
            }
        }
        
        crash_files.sort_by_key(|(modified, _)| std::cmp::Reverse(*modified));
        let crash_files: Vec<PathBuf> = crash_files.into_iter().map(|(_, path)| path).collect();
        let crash_file = match process_id.and_then(session_of_process) {
            Some(session) => report_of_game(&crash_files, &session.log, session.minecraft_version.as_deref()),
            None => crash_files.into_iter().next(),
        };

        // 3. If found, read content and optionally emit events
        if let Some(crash_file_path) = crash_file {
            log::info!("Found latest crash report: {:?}", crash_file_path);
            
            match async_fs::read_to_string(&crash_file_path).await {
                Ok(content) => {
                    // Only emit events if process_id is provided
                    if let Some(pid) = process_id {
                        let file_name = crash_file_path.file_name().unwrap_or_default().to_string_lossy();
                        let message_to_log = format!("[CRASH REPORT - {}]:\n{}", file_name, content);
                        
                        // Store content using process_id
                        self.crash_report_contents.insert(pid, content.clone());
                        log::info!("Stored crash report content for process {}", pid);
                        
                        // Emit CrashReportContentAvailable event
                        let crash_report_available_payload = crate::state::event_state::CrashReportContentAvailablePayload {
                            process_id: pid,
                            content: content.clone(),
                        };
                        let event_payload = EventPayload {
                            event_id: Uuid::new_v4(),
                            event_type: EventType::CrashReportContentAvailable,
                            target_id: Some(pid),
                            message: serde_json::to_string(&crash_report_available_payload).unwrap_or_default(),
                            progress: None,
                            error: None,
                        };
                        if let Err(e) = app_state.event_state.emit(event_payload).await {
                            log::error!("Failed to emit CrashReportContentAvailable: {}", e);
                        }
                        
                        // Emit as MinecraftOutput (for log window)
                        let log_event_payload = EventPayload {
                            event_id: Uuid::new_v4(),
                            event_type: EventType::MinecraftOutput,
                            target_id: Some(pid),
                            message: message_to_log,
                            progress: None,
                            error: None,
                        };
                        if let Err(e) = app_state.event_state.emit(log_event_payload).await {
                            log::error!("Failed to emit crash report as MinecraftOutput: {}", e);
                        } else {
                            log::info!("Emitted crash report as MinecraftOutput for log window");
                        }
                        
                        log::info!("Successfully fetched and emitted crash report for process {}", pid);
                    } else {
                        log::info!("Fetched crash report without process_id, skipping event emission");
                    }
                    
                    Ok(Some(content))
                }
                Err(e) => {
                    log::error!("Failed to read crash report file {:?}: {}", crash_file_path, e);
                    Err(AppError::Io(e))
                }
            }
        } else {
            log::info!("No crash report files found in {:?} for profile {}", crash_reports_dir, profile_id);
            Ok(None)
        }
    }

    pub fn launch_once(&self, profile_id: Uuid, launch: impl Future<Output = ()> + Send + 'static) {
        spawn_once(&self.launching_processes, profile_id, launch);
    }

    /// Removes a task handle from the launching_processes map
    pub fn remove_launching_process(&self, profile_id: Uuid) {
        log::info!("Removing launching task for profile ID: {}", profile_id);
        self.launching_processes.remove(&profile_id);
    }

    /// Aborts an ongoing launch process for the given profile ID
    pub fn abort_launch_process(&self, profile_id: Uuid) -> Result<()> {
        if let Some((_, handle)) = self.launching_processes.remove(&profile_id) {
            log::info!("Aborting launch task for profile ID: {}", profile_id);

            // Abort the task
            handle.abort();
            log::info!(
                "Successfully aborted launch task for profile ID: {}",
                profile_id
            );

            return Ok(());
        } else {
            log::warn!("No launching task found for profile ID: {}", profile_id);
            return Err(AppError::Other(format!(
                "No launching task found for profile ID: {}",
                profile_id
            )));
        }
    }

    /// Checks if a profile has an ongoing launch process
    pub fn has_launching_process(&self, profile_id: Uuid) -> bool {
        self.launching_processes.contains_key(&profile_id)
    }

    // Helper function to execute post-exit hook with flatter structure
    async fn execute_post_exit_hook_if_needed(
        success: bool,
        state: &State,
        process_id: Uuid,
        removed_process: &Option<Process>,
    ) {
        // Early return if process was not successful
        if !success {
            return;
        }

        // Get hook from process metadata (captured at start time) instead of current config
        let hook = match removed_process {
            Some(process) => match &process.metadata.post_exit_hook {
                Some(h) => h,
                None => return, // No hook was configured when process started
            },
            None => return, // No process metadata available
        };

        log::info!(
            "Executing post-exit hook for process {}: {}",
            process_id,
            hook
        );

        let removed_process_inner = match removed_process {
            Some(p) => p,
            None => {
                log::warn!(
                    "No process metadata available for post-exit hook for process {}",
                    process_id
                );
                return;
            }
        };

        let profile = match state
            .profile_manager
            .get_profile(removed_process_inner.metadata.profile_id)
            .await
        {
            Ok(p) => p,
            Err(e) => {
                log::error!(
                    "Could not get profile for post-exit hook for process {}: {}",
                    process_id,
                    e
                );
                return;
            }
        };

        let game_directory = match state
            .profile_manager
            .calculate_instance_path_for_profile(&profile)
        {
            Ok(dir) => dir,
            Err(_) => {
                log::error!(
                    "Could not determine game directory for post-exit hook for process {}",
                    process_id
                );
                return;
            }
        };

        // Execute hook without waiting for completion (fire and forget)
        let hook_command = hook.clone();
        let game_dir_clone = game_directory.clone();
        tokio::spawn(async move {
            let mut cmd = hook_command.split(' ');
            let command = match cmd.next() {
                Some(c) => c,
                None => return,
            };

            match std::process::Command::new(command)
                .args(cmd.collect::<Vec<&str>>())
                .current_dir(&game_dir_clone)
                .spawn()
            {
                Ok(_) => {
                    log::info!(
                        "Post-exit hook spawned successfully for process {}",
                        process_id
                    );
                }
                Err(e) => {
                    log::error!(
                        "Failed to spawn post-exit hook for process {}: {}",
                        process_id,
                        e
                    );
                }
            }
        });
    }

    // Private helper to schedule the auto-opening of the log window
    #[cfg(desktop)]
    fn schedule_auto_open_log_window(&self, process_id: Uuid) {
        let app_handle_clone = Arc::clone(&self.app_handle);

        tokio::spawn(async move {
            match crate::state::State::get().await {
                Ok(global_state) => {
                    let launcher_config = global_state.config_manager.get_config().await;
                    if launcher_config.open_logs_after_starting {
                        log::info!(
                            "Config: Attempting to auto-open log windows for process {}",
                            process_id
                        );

                        // Open the new minecraft log window
                        match crate::commands::process_command::open_minecraft_log_window(
                            (*app_handle_clone).clone(),
                            None, // No crashed process - this is auto-open on launch
                        )
                        .await
                        {
                            Ok(()) => log::info!(
                                "Minecraft log window successfully auto-opened for process {}.",
                                process_id
                            ),
                            Err(e) => log::error!(
                                "Error auto-opening minecraft log window for process {}: {:?}",
                                process_id,
                                e
                            ),
                        }

                    } else {
                        log::debug!(
                            "Config: Auto-open log window is disabled for process {}",
                            process_id
                        );
                    }
                }
                Err(e) => {
                    log::error!("Failed to get global state to check for auto-opening log window for process {}: {:?}", process_id, e);
                }
            }
        });
    }
}

#[async_trait]
impl PostInitializationHandler for ProcessManager {
    async fn on_state_ready(&self, app_handle: Arc<tauri::AppHandle>) -> Result<()> {
        log::trace!("ProcessManager: on_state_ready called. Performing post-initialization tasks.");

        self.ensure_loaded().await?;
        log::trace!("ProcessManager: Finished load_processes.");

        let manager_clone_periodic_check_processes = Arc::clone(&self.processes);
        let app_handle_for_periodic_check = Arc::clone(&app_handle);

        tokio::spawn(Self::periodic_process_check(
            app_handle_for_periodic_check,
            manager_clone_periodic_check_processes,
        ));
        log::trace!("ProcessManager: Spawned periodic_process_check task.");

        let metrics_processes_arc = Arc::clone(&self.processes);
        tokio::spawn(Self::periodic_metrics_collector(metrics_processes_arc));
        log::trace!("ProcessManager: Spawned periodic_metrics_collector task.");

        log::trace!("ProcessManager: Successfully completed on_state_ready.");
        Ok(())
    }
}

pub fn spawn_once(
    launches: &DashMap<Uuid, JoinHandle<()>>,
    profile_id: Uuid,
    launch: impl Future<Output = ()> + Send + 'static,
) {
    match launches.entry(profile_id) {
        Entry::Occupied(running) if !running.get().is_finished() => {
            log::info!("Profile {} is already starting, ignoring the second start", profile_id);
        }
        entry => {
            log::info!("Adding launching task for profile ID: {}", profile_id);
            entry.insert(tokio::spawn(launch));
        }
    }
}

pub fn default_processes_path() -> PathBuf {
    LAUNCHER_DIRECTORY.root_dir().join(PROCESSES_FILENAME)
}
