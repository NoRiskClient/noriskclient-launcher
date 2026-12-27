#![cfg_attr(mobile, allow(unused_imports, unused_macros, dead_code))]

// Public only for the integration tests in tests/, so rustc still reports dead code.
#[cfg(feature = "test-api")]
#[macro_use]
pub mod utils;
#[cfg(not(feature = "test-api"))]
#[macro_use]
mod utils;
#[cfg(all(desktop, feature = "test-api"))]
pub mod ads;
#[cfg(all(desktop, not(feature = "test-api")))]
mod ads;
#[cfg(all(desktop, feature = "test-api"))]
pub mod cli;
#[cfg(all(desktop, not(feature = "test-api")))]
mod cli;
#[cfg(feature = "test-api")]
pub mod commands;
#[cfg(not(feature = "test-api"))]
mod commands;
#[cfg(feature = "test-api")]
pub mod config;
#[cfg(not(feature = "test-api"))]
mod config;
#[cfg(feature = "test-api")]
pub mod error;
#[cfg(not(feature = "test-api"))]
mod error;
#[cfg(feature = "test-api")]
pub mod feature_flags;
#[cfg(not(feature = "test-api"))]
mod feature_flags;
#[cfg(feature = "test-api")]
pub mod friends;
#[cfg(not(feature = "test-api"))]
mod friends;
#[cfg(feature = "test-api")]
pub mod live;
#[cfg(not(feature = "test-api"))]
mod live;
#[cfg(feature = "test-api")]
pub mod voice;
#[cfg(not(feature = "test-api"))]
mod voice;
#[cfg(feature = "test-api")]
pub mod integrations;
#[cfg(not(feature = "test-api"))]
mod integrations;
#[cfg(feature = "test-api")]
pub mod ipc_guard;
#[cfg(not(feature = "test-api"))]
mod ipc_guard;
#[cfg(feature = "test-api")]
pub mod logging;
#[cfg(not(feature = "test-api"))]
mod logging;
#[cfg(feature = "test-api")]
pub mod minecraft;
#[cfg(not(feature = "test-api"))]
mod minecraft;
#[cfg(feature = "test-api")]
pub mod state;
#[cfg(not(feature = "test-api"))]
mod state;
#[cfg(all(desktop, feature = "test-api"))]
pub mod sync;
#[cfg(all(desktop, not(feature = "test-api")))]
mod sync;
#[cfg(all(desktop, feature = "test-api"))]
pub mod support;
#[cfg(all(desktop, not(feature = "test-api")))]
mod support;

#[cfg(target_os = "ios")]
mod ios;

#[cfg(target_os = "android")]
mod android;

use futures::FutureExt;
use log::{error, info, trace};
use std::sync::Arc;
use tauri::Listener;
use tauri::Manager;
#[cfg(desktop)]
use tauri_plugin_deep_link::DeepLinkExt;
#[cfg(desktop)]
use utils::updater_utils;

use commands::analytics_command::track_analytics_event;
use commands::font_command::list_system_fonts;
#[cfg(desktop)]
use commands::process_command::{
    fetch_crash_report, focus_main_window, get_log_view_rows, get_log_view_status,
    get_log_view_text, get_process, get_process_log_cursor,
    get_processes, open_minecraft_log_window, open_single_log_window,
    set_discord_state, stop_process,
};
use commands::minecraft_auth_command::{
    begin_login, cancel_login, cancel_username_setup, check_username, choose_username, get_accounts, get_active_account, is_awaiting_username, is_flatpak, move_account, remove_account, review_login, set_active_account
};
use commands::twitch_command::{
    twitch_available_scopes, twitch_begin_device_login, twitch_cancel_login, twitch_is_linked,
    twitch_unlink,
};
use commands::minecraft_command::{
    apply_skin_from_base64,
    get_active_skin,
    // Local skin database commands
    get_all_skins,
    get_fabric_loader_versions,
    get_forge_versions,
    get_minecraft_versions,
    get_neoforge_versions,
    get_quilt_loader_versions,
    // Skin management commands
    get_user_skin_data,
    ping_minecraft_server,
    remove_skin,
    save_skin_image,
    update_skin_properties,
};
#[cfg(desktop)]
use commands::profile_command::{
    abort_profile_launch,
    batch_check_content_installed, check_for_group_migration_command, copy_profile, copy_world,
    create_profile, delete_profile, delete_world,
    export_profile, get_all_profiles_and_last_played, get_local_content,
    get_log_file_content,
    get_norisk_packs_resolved, get_profile, get_profile_directory_level, get_profile_directory_size, add_profile_files,
    delete_profile_entry, rename_profile_entry,
    get_profile_directory_structure, get_profile_log_files,
    get_servers_for_profile, edit_servers_for_profile,
    get_default_jvm_args, get_default_memory_max_mb, patch_profile, get_system_ram_mb, get_worlds_for_profile,
    export_world, import_profile, import_world, is_content_installed, is_profile_launching, accept_missing_pack_files,
    launch_profile, list_profile_backups, list_profile_screenshots, rename_profile_screenshot, open_profile_folder,
    preview_import_pack, refresh_norisk_packs, refresh_standard_versions,
    repair_profile,
    get_profile_store_status, reimport_profiles_from_legacy_json,
    resolve_loader_version, restore_profile_backup, search_profiles,
};

// Use statements for registered commands only
#[cfg(desktop)]
use commands::curseforge_commands::{get_curseforge_mods_by_ids, download_and_install_curseforge_modpack_command, get_curseforge_file_changelog_command, get_curseforge_mod_description_command};

#[cfg(desktop)]
use commands::modrinth_commands::{
    check_mod_updates_unified_command, download_and_install_modrinth_modpack,
    clear_content_cache_command, get_modrinth_tags_command,
    get_modrinth_mod_versions,
    get_modpack_versions_unified_command, get_modrinth_project_details, get_modrinth_project_members,
    search_modrinth_projects, search_mods_unified_command, get_mod_versions_unified_command,
    switch_modpack_version_command
};

use commands::file_command::{get_icons_for_archives, list_launcher_logs, open_file_directory};
#[cfg(desktop)]
use commands::file_command::{delete_file, list_all_mc_logs, list_crash_reports, list_process_logs};

// Import config commands
use commands::config_commands::{get_app_version, get_launcher_config, get_sandbox_unavailable_reason, is_experimental_mode, is_streaming_detected, set_launcher_config};
use commands::legal_commands::{acknowledge_legal_documents, acknowledge_legal_notice, get_legal_status};
#[cfg(desktop)]
use tauri::{
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
};

// Import path commands
use commands::path_commands::get_launcher_directory;
#[cfg(desktop)]
use commands::path_commands::resolve_image_path;

// Import cape commands
use commands::cape_command::{
    browse_capes, check_is_moderator, delete_cape, download_template_and_open_explorer, equip_cape,
    get_player_capes, unequip_cape, upload_cape, add_favorite_cape, remove_favorite_cape,
    get_capes_by_hashes, get_owned_capes_list,
};

use commands::cosmetic_command::{
    get_equipped_cosmetics, get_equipped_cosmetics_cached, get_random_local_emote,
};
use commands::icon_command::{
    get_selected_player_icon, get_selected_player_icon_cached,
};

// Import vanilla cape commands
use commands::vanilla_cape_command::{
    get_owned_vanilla_capes, equip_vanilla_cape,
};

// Import Assets commands
use commands::assets_command::get_or_download_asset_model;

// Import NRC commands
use commands::nrc_commands::get_launcher_news_command;
#[cfg(desktop)]
use commands::nrc_commands::{check_update_available_command, download_and_install_update_command, get_launcher_update_command};

// Import Content commands
#[cfg(desktop)]
use commands::content_command::{
    bulk_toggle_mod_updates, copy_contents_to_profile, detect_dropped_content, import_schematics_to_profile,
    install_content_to_profile, install_local_content_to_profile,
    switch_content_version, toggle_content_from_profile, toggle_contents_from_profile,
    find_mod_conflicts, update_contents_from_profile,
    uninstall_contents_from_profile,
    toggle_mod_updates,
    uninstall_content_from_profile,
};

// Import Java commands
#[cfg(desktop)]
use commands::java_command::{
    detect_java_installations_command, get_java_info_command,
    validate_java_path_command,
};

use commands::friends_command::{
    get_friends, get_stored_friends, get_pending_requests, get_friends_user, send_friend_request,
    accept_friend_request, deny_friend_request, remove_friend, set_online_status,
    toggle_friend_ping, update_privacy_setting, get_or_create_chat,
    get_private_chats, get_chat_messages, get_stored_messages, sync_chat_messages, send_chat_message, send_chat_images, mark_chat_read,
    chat_capabilities, edit_chat_message,
    delete_chat_message, add_message_reaction,
    remove_message_reaction,
};
#[cfg(desktop)]
use commands::friends_command::{open_chat_window, open_friends_window};

#[cfg(target_os = "macos")]
pub fn restart_without_rosetta() {
    utils::rosetta::restart_natively();
}

#[cfg(desktop)]
pub fn handle_sandbox_helper() -> bool {
    minecraft::launch::sandbox_runtime::handle_helper_invocation()
}

#[cfg(target_os = "linux")]
fn should_disable_nvidia_explicit_sync(env_is_set: bool, nvidia_driver_active: bool) -> bool {
    !env_is_set && nvidia_driver_active
}

#[cfg(target_os = "linux")]
fn configure_linux_webview_env() {
    let nvidia_driver_active = std::path::Path::new("/proc/driver/nvidia/version").exists()
        || std::path::Path::new("/dev/nvidiactl").exists();
    if should_disable_nvidia_explicit_sync(
        std::env::var_os("__NV_DISABLE_EXPLICIT_SYNC").is_some(),
        nvidia_driver_active,
    ) {
        std::env::set_var("__NV_DISABLE_EXPLICIT_SYNC", "1");
    }
}

#[cfg(all(test, target_os = "linux"))]
mod linux_webview_env_tests {
    use super::should_disable_nvidia_explicit_sync;

    #[test]
    fn only_sets_the_nvidia_workaround_when_needed_and_unset() {
        assert!(should_disable_nvidia_explicit_sync(false, true));
        assert!(!should_disable_nvidia_explicit_sync(true, true));
        assert!(!should_disable_nvidia_explicit_sync(false, false));
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    #[cfg(target_os = "android")]
    android::ensure_home_dir();

    #[cfg(target_os = "linux")]
    configure_linux_webview_env();
    #[cfg(target_os = "linux")]
    let webkit_notes = [
        utils::webkit_gpu_linux::prepare(),
        utils::webkit_gpu_linux::keep_colors(),
        utils::webkit_video_linux::prepare(),
    ];

    let runtime = tokio::runtime::Runtime::new().expect("failed to create tokio runtime");
    tauri::async_runtime::set(runtime.handle().clone());
    let _runtime_guard = runtime.enter();

    runtime.block_on(async {
        if let Err(e) = logging::setup_logging().await {
            eprintln!("FEHLER: Logging konnte nicht initialisiert werden: {}", e);
        }
    });

    #[cfg(desktop)]
    utils::startup_failure::watch_for_panics();

    info!("Starting NoRiskClient Launcher...");
    utils::api_base::log_active_overrides();
    #[cfg(target_os = "linux")]
    for note in webkit_notes.into_iter().flatten() {
        info!("{note}");
    }

    let builder = tauri::Builder::default();
    #[cfg(desktop)]
    let builder = builder
        .plugin(tauri_plugin_single_instance::init(|app, argv, _cwd| {
            let logged_args: Vec<String> = argv
                .iter()
                .map(|a| match url::Url::parse(a) {
                    Ok(u) if u.scheme() == "norisk" => {
                        format!("norisk://{}{} (query hidden)", u.host_str().unwrap_or_default(), u.path())
                    }
                    _ => a.clone(),
                })
                .collect();
            info!("SingleInstance plugin: Second instance triggered with args: {:?}", logged_args);

            // If the second invocation carried a CLI subcommand we recognize,
            // service it instead of bringing the window to the front.
            if cli::dispatch_hot_start(app, argv.clone()) {
                return;
            }

            utils::main_window::show(app);
        }));
    let builder = builder
        .plugin(tauri_plugin_process::init())
        .plugin(tauri_plugin_fs::init());
    #[cfg(desktop)]
    let builder = builder
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_cli::init())
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                utils::main_window::close_requested(window, api);
            }
            if matches!(event, tauri::WindowEvent::CloseRequested { .. } | tauri::WindowEvent::Destroyed) {
                ads::host_closing(window.app_handle(), window.label());
            }
            if matches!(event, tauri::WindowEvent::Destroyed) {
                utils::friends_window::destroyed(window.app_handle(), window.label());
                voice::service::window_gone(window.label());
            }
        })
        .on_page_load(|webview, payload| {
            if payload.event() == tauri::webview::PageLoadEvent::Started {
                voice::service::window_gone(webview.label());
            }
        })
        .plugin(tauri_plugin_deep_link::init())
        .plugin(ads::plugin());
    #[cfg(windows)]
    let builder = builder.plugin(utils::window_borders::plugin());
    #[cfg(mobile)]
    let builder = builder.plugin(tauri_plugin_haptics::init());
    builder
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_clipboard_manager::init())
        .setup(|app| {
            let app_handle = app.handle().clone();

            // CLI cold-start: handle subcommands (version short-circuits GUI;
            // launch fires asynchronously after State::init completes).
            #[cfg(desktop)]
            if cli::dispatch_cold_start(&app_handle) {
                return Ok(());
            }

            commands::legal_commands::request_updates_at_startup();

            // Task for State Init and Updater Window
            let (windows_built, updater_window) =
                tokio::sync::oneshot::channel::<Option<tauri::WebviewWindow>>();
            let state_init_app_handle = app_handle.clone();
            tauri::async_runtime::spawn(async move {
                let updater_window = updater_window.map(|built| built.ok().flatten()).shared();

                // --- State Initialization ---
                info!("Initiating state initialization...");
                if let Err(e) = state::state_manager::State::init(Arc::new(state_init_app_handle.clone())).await {
                    error!("CRITICAL: Failed to initialize state: {}", e);
                    if let Some(win) = updater_window.clone().await {
                        if let Err(close_err) = win.close() {
                            error!("Failed to close updater window after state init error: {}", close_err);
                        }
                    }
                    {
                        use tauri_plugin_dialog::{
                            DialogExt, MessageDialogButtons, MessageDialogKind,
                        };

                        let can_reset = e.is_database_failure();
                        let buttons = if can_reset {
                            MessageDialogButtons::OkCancelCustom(
                                "Reset database and restart".to_string(),
                                "Quit".to_string(),
                            )
                        } else {
                            MessageDialogButtons::OkCustom("Quit".to_string())
                        };
                        let confirmed = state_init_app_handle
                            .dialog()
                            .message(utils::startup_failure::message(&e))
                            .kind(MessageDialogKind::Error)
                            .title(utils::startup_failure::TITLE)
                            .buttons(buttons)
                            .blocking_show();

                        if can_reset && confirmed {
                            match state::db::quarantine_database().await {
                                Ok(moved) => {
                                    info!("Database moved aside to {:?}, restarting", moved);
                                    state_init_app_handle.restart();
                                }
                                Err(err) => {
                                    error!("Could not move the database aside: {}", err);
                                    let _ = state_init_app_handle
                                        .dialog()
                                        .message(format!("{}", err))
                                        .kind(MessageDialogKind::Error)
                                        .title("NoRisk Launcher - Reset Failed")
                                        .blocking_show();
                                }
                            }
                        }
                    }
                    std::process::exit(1);
                }
                info!("State initialization finished successfully.");
                feature_flags::start(state_init_app_handle.clone());

                // Sweep last session's throwaway temp profiles into the trash
                // (non-blocking, best-effort). The trash's purge_expired retention
                // then deletes them for good. See utils::trash_utils.
                #[cfg(desktop)]
                tauri::async_runtime::spawn(async {
                    utils::trash_utils::reap_temp_profiles().await;
                });

                #[cfg(desktop)]
                tauri::async_runtime::spawn_blocking(utils::game_sessions::remove_stale);

                #[cfg(desktop)]
                {
                    if let Ok(state) = state::state_manager::State::get().await {
                        utils::streaming_detect::set_watching(
                            state.config_manager.get_config().await.streamer_mode == state::config_state::StreamerMode::Auto,
                        );
                    }
                    utils::streaming_detect::spawn(state_init_app_handle.clone());
                }

                tauri::async_runtime::spawn(async {
                    if let Err(e) =
                        commands::skin_render_command::prune_skin_renders(30).await
                    {
                        log::warn!("Failed to prune skin renders: {}", e);
                    }
                });

                // Issue #130: recover disk from pre-fix runaway logs.
                #[cfg(desktop)]
                tauri::async_runtime::spawn(async {
                    utils::log_archive::cleanup_oversized_logs().await;
                });

                // Issue #242: drop stale/orphan cached jars (debounced, best-effort).
                #[cfg(desktop)]
                tauri::async_runtime::spawn(async {
                    utils::mod_cache_cleanup::run_startup_cleanup().await;
                });

                #[cfg(any(windows, target_os = "macos", target_os = "linux"))]
                commands::clip_commands::start_on_launch(state_init_app_handle.clone());

                #[cfg(desktop)]
                {
                utils::background_updater::install_from_last_session(&state_init_app_handle, updater_window.clone()).await;
                utils::background_updater::spawn(state_init_app_handle.clone());
                utils::asset_sync::spawn();
                }

                if let Some(win) = updater_window.await {
                    let _ = win.close();
                }

                #[cfg(desktop)]
                {
                info!("Updater process finished. Attempting to show main window...");
                if let Some(main_window) = utils::main_window::window(&state_init_app_handle) {
                    match main_window.show() {
                        Ok(_) => {
                            info!("Main window shown successfully.");
                            if let Err(e) = main_window.set_focus() {
                                error!("Failed to focus main window (non-critical): {}", e);
                            }
                        }
                        Err(e) => {
                            error!("CRITICAL: Failed to show main window: {}", e);

                            #[cfg(target_os = "windows")]
                            {
                                use tauri_plugin_dialog::{DialogExt, MessageDialogKind};
                                let _ = state_init_app_handle
                                    .dialog()
                                    .message("The NoRisk Launcher encountered a critical error.\n\n\
                                        Please join our Discord for support:\n\
                                        https://discord.norisk.gg")
                                    .kind(MessageDialogKind::Error)
                                    .title("NoRisk Launcher - Critical Error")
                                    .blocking_show();
                            }

                            std::process::exit(1);
                        }
                    }
                } else {
                    error!("CRITICAL: Could not get main window handle!");

                    #[cfg(target_os = "windows")]
                    {
                        use tauri_plugin_dialog::{DialogExt, MessageDialogKind};
                        let _ = state_init_app_handle
                            .dialog()
                            .message("The NoRisk Launcher encountered a critical error.\n\n\
                                Please join our Discord for support:\n\
                                https://discord.norisk.gg")
                            .kind(MessageDialogKind::Error)
                            .title("NoRisk Launcher - Critical Error")
                            .blocking_show();
                    }

                    std::process::exit(1);
                }
                }
            });

            #[cfg(desktop)]
            let main_window = tauri::WebviewWindowBuilder::from_config(&app_handle, &app.config().app.windows[0])?
                .transparent(cfg!(not(target_os = "linux")))
                .on_page_load(|webview, payload| {
                    if payload.event() == tauri::webview::PageLoadEvent::Started {
                        ads::launcher_page_reloaded(webview.app_handle());
                    }
                })
                .build();
            #[cfg(desktop)]
            if let Err(e) = main_window {
                utils::startup_failure::quit(&utils::startup_failure::window_error(&app_handle, e));
            }
            #[cfg(mobile)]
            if app.get_webview_window("main").is_none() {
                tauri::WebviewWindowBuilder::from_config(&app_handle, &app.config().app.windows[0])?
                    .on_navigation(commands::in_app_login::intercept_microsoft_redirect(app_handle.clone()))
                    .build()?;
            }
            #[cfg(target_os = "ios")]
            ios::prepare_webviews_for_app_layout(&app_handle);
            #[cfg(desktop)]
            let updater_window = match updater_utils::create_updater_window(&app_handle) {
                Ok(win) => {
                    trace!("Updater window created successfully (initially hidden).");
                    Some(win)
                }
                Err(e) => {
                    error!("Failed to create updater window: {}", e);
                    None
                }
            };
            #[cfg(mobile)]
            let updater_window = None;
            let _ = windows_built.send(updater_window);

            #[cfg(desktop)]
            {

            // --- Initialize System Tray (Tauri 2.0) ---
            let show_item = MenuItem::with_id(app, "show", "Show NoRisk Launcher", true, None::<&str>)?;
            let quit_item = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&show_item, &quit_item])?;

            let _tray = TrayIconBuilder::new()
                .menu(&menu)
                .show_menu_on_left_click(false)
                .tooltip("NoRisk Client Launcher")
                .icon(app.default_window_icon().unwrap().clone())
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "show" => utils::main_window::show(app),
                    "quit" => utils::main_window::quit(app),
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| match event {
                    TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } => utils::main_window::toggle(tray.app_handle()),
                    TrayIconEvent::DoubleClick {
                        button: MouseButton::Left,
                        ..
                    } => utils::main_window::show(tray.app_handle()),
                    _ => {}
                })
                .build(app)?;

            // --- Deep Link Setup ---
            // Register deep link schemes (needed for dev mode on Windows/Linux)
            if config::development_directory().is_some() {
                info!("Deep link schemes left alone, this launcher runs in its own directory");
            } else if let Err(e) = app.deep_link().register_all() {
                error!("Failed to register deep link schemes: {}", e);
            } else {
                info!("Deep link schemes registered successfully.");
                #[cfg(target_os = "linux")]
                if let Err(e) = utils::deep_link_entry_linux::add_icon(&app_handle) {
                    error!("Failed to add the icon to the deep link entry: {}", e);
                }
            }

            app.manage(utils::deep_link_utils::PendingDeepLinks::default());

            let deep_link_app_handle = app_handle.clone();
            app.deep_link().on_open_url(move |event| {
                let handle = deep_link_app_handle.clone();
                let urls = event.urls();
                info!("Deep link received ({} URL(s))", urls.len());
                tauri::async_runtime::spawn(async move {
                    utils::deep_link_utils::handle_deep_link(&handle, urls).await;
                });
            });

            if let Ok(Some(urls)) = app.deep_link().get_current() {
                info!("Cold-start deep link detected ({} URL(s))", urls.len());
                let cold_start_handle = app_handle.clone();
                tauri::async_runtime::spawn(async move {
                    utils::deep_link_utils::handle_deep_link(&cold_start_handle, urls).await;
                });
            }
            // --- End Deep Link Setup ---
            }

            // --- Handle .noriskpack file opening on initial startup (all platforms) ---
            // The single-instance plugin does not handle the *very first* launch with arguments.
            // We still need to check std::env::args() here for that first launch.
            /*info!("Checking for startup file arguments...");
            let startup_args: Vec<String> = std::env::args().collect();
            if startup_args.len() > 1 { // args[0] is exe path, check if there are more
                let handle_clone = app_handle.clone();
                tauri::async_runtime::spawn(async move {
                    // Pass all startup_args; handle_noriskpack_file_paths will skip the exe path if needed
                    norisk_packs::handle_noriskpack_file_paths(&handle_clone, startup_args).await;
                });
            }*/
            // --- End .noriskpack handling on startup ---

            utils::screen_time::spawn(app_handle.clone());

            // --- Register Focus Event Listener for Discord RPC ---
            #[cfg(desktop)]
            if let Some(main_window) = utils::main_window::window(&app_handle) {
                let focus_app_handle = app_handle.clone();
                main_window.listen("tauri://focus", move |_event| {
                    let _listener_app_handle = focus_app_handle.clone();
                    tokio::spawn(async move {
                        trace!("Main window focus event received. Triggering DiscordManager handler.");
                        match state::state_manager::State::get().await {
                            Ok(state_manager_instance) => {
                                if let Err(e) = state_manager_instance.discord_manager.handle_focus_event().await {
                                    error!("Error during DiscordManager focus handling: {}", e);
                                }
                            }
                            Err(e) => {
                                error!("Focus event listener: Failed to get global state using State::get(): {}", e);
                            }
                        }
                    });
                });
            } else {
                error!("Could not get main window handle to attach focus listener!");
            }

            Ok(())
        })
        .invoke_handler(ipc_guard::guard(
            ipc_guard::launcher_permits,
            tauri::generate_handler![
            #[cfg(desktop)]
            commands::ads_command::ads_refresh,
            #[cfg(desktop)]
            commands::ads_command::ads_set_bounds,
            #[cfg(desktop)]
            commands::ads_command::ads_hide,
            #[cfg(desktop)]
            commands::ads_command::ads_cover,
            #[cfg(desktop)]
            commands::ads_command::ads_show_consent,
            #[cfg(desktop)]
            commands::ads_command::ads_status,
            #[cfg(desktop)]
            commands::ads_command::ads_consent_action,
            #[cfg(desktop)]
            commands::ads_command::ads_forget_consent,
            #[cfg(desktop)]
            utils::mod_cache_cleanup::debug_list_expected_cache_filenames,
            #[cfg(desktop)]
            utils::mod_cache_cleanup::clean_mod_cache_command,
            list_system_fonts,
            #[cfg(desktop)]
            create_profile,
            #[cfg(desktop)]
            get_profile,
            #[cfg(desktop)]
            delete_profile,
            #[cfg(desktop)]
            repair_profile,
            #[cfg(desktop)]
            resolve_loader_version,
            #[cfg(desktop)]
            list_profile_backups,
            #[cfg(desktop)]
            restore_profile_backup,
            #[cfg(desktop)]
            commands::profile_command::list_removed_standard_profiles,
            #[cfg(desktop)]
            commands::profile_command::restore_standard_profile,
            #[cfg(desktop)]
            get_profile_store_status,
            #[cfg(desktop)]
            reimport_profiles_from_legacy_json,
            #[cfg(desktop)]
            search_profiles,
            get_minecraft_versions,
            #[cfg(desktop)]
            launch_profile,
            #[cfg(desktop)]
            abort_profile_launch,
            #[cfg(desktop)]
            is_profile_launching,
            #[cfg(desktop)]
            accept_missing_pack_files,
            #[cfg(desktop)]
            get_processes,
            #[cfg(desktop)]
            get_process,
            #[cfg(desktop)]
            stop_process,
            #[cfg(desktop)]
            open_minecraft_log_window,
            #[cfg(desktop)]
            open_single_log_window,
            #[cfg(desktop)]
            focus_main_window,
            begin_login,
            cancel_login,
            is_flatpak,
            is_awaiting_username,
            check_username,
            choose_username,
            cancel_username_setup,
            remove_account,
            review_login,
            move_account,
            get_active_account,
            set_active_account,
            get_accounts,
            twitch_available_scopes,
            twitch_begin_device_login,
            twitch_cancel_login,
            twitch_unlink,
            twitch_is_linked,
            #[cfg(desktop)]
            search_modrinth_projects,
            #[cfg(desktop)]
            search_mods_unified_command,
            #[cfg(desktop)]
            get_mod_versions_unified_command,
            #[cfg(desktop)]
            get_modpack_versions_unified_command,
            #[cfg(desktop)]
            get_curseforge_mods_by_ids,
            #[cfg(desktop)]
            download_and_install_curseforge_modpack_command,
            #[cfg(desktop)]
            get_curseforge_file_changelog_command,
            #[cfg(desktop)]
            get_curseforge_mod_description_command,
            #[cfg(desktop)]
            get_modrinth_mod_versions,
            #[cfg(desktop)]
            get_modrinth_project_details,
            #[cfg(desktop)]
            get_modrinth_project_members,
            #[cfg(desktop)]
            check_mod_updates_unified_command,
            get_icons_for_archives,
            #[cfg(desktop)]
            get_norisk_packs_resolved,
            #[cfg(desktop)]
            get_process_log_cursor,
            #[cfg(desktop)]
            get_log_view_status,
            #[cfg(desktop)]
            get_log_view_rows,
            #[cfg(desktop)]
            get_log_view_text,
            #[cfg(desktop)]
            fetch_crash_report,
            #[cfg(desktop)]
            get_system_ram_mb,
            #[cfg(desktop)]
            get_default_memory_max_mb,
            #[cfg(desktop)]
            get_default_jvm_args,
            #[cfg(desktop)]
            patch_profile,
            #[cfg(desktop)]
            open_profile_folder,
            #[cfg(desktop)]
            import_profile,
            #[cfg(desktop)]
            preview_import_pack,
            get_fabric_loader_versions,
            get_forge_versions,
            get_neoforge_versions,
            get_quilt_loader_versions,
            #[cfg(desktop)]
            delete_file,
            open_file_directory,
            commands::file_command::reveal_file,
            #[cfg(desktop)]
            download_and_install_modrinth_modpack,
            #[cfg(desktop)]
            get_profile_directory_structure,
            #[cfg(desktop)]
            get_profile_directory_level,
            #[cfg(desktop)]
            get_profile_directory_size,
            #[cfg(desktop)]
            commands::mod_config_command::list_mod_config_files,
            #[cfg(desktop)]
            commands::mod_config_command::read_mod_config_file,
            #[cfg(desktop)]
            commands::mod_config_command::write_mod_config_file,
            #[cfg(desktop)]
            add_profile_files,
            #[cfg(desktop)]
            rename_profile_entry,
            #[cfg(desktop)]
            delete_profile_entry,
            #[cfg(desktop)]
            copy_profile,
            #[cfg(desktop)]
            export_profile,
            get_launcher_config,
            is_experimental_mode,
            get_sandbox_unavailable_reason,
            is_streaming_detected,
            get_legal_status,
            acknowledge_legal_documents,
            acknowledge_legal_notice,
            commands::ads_choice_command::get_ads_choice,
            commands::ads_choice_command::set_ads_choice,
            commands::ads_choice_command::reset_ads_choice,
            commands::ads_choice_command::launcher_used_since,
            set_launcher_config,
            get_launcher_directory,
            #[cfg(desktop)]
            resolve_image_path,
            #[cfg(desktop)]
            commands::path_commands::upload_profile_images,
            get_user_skin_data,
            apply_skin_from_base64,
            get_active_skin,
            get_all_skins,
            remove_skin,
            save_skin_image,
            update_skin_properties,
            #[cfg(desktop)]
            set_discord_state,
            browse_capes,
            get_player_capes,
            get_selected_player_icon,
            get_selected_player_icon_cached,
            get_equipped_cosmetics,
            commands::cosmetic_command::get_wishlist,
            get_equipped_cosmetics_cached,
            get_random_local_emote,
            get_owned_capes_list,
            equip_cape,
            delete_cape,
            check_is_moderator,
            upload_cape,
            unequip_cape,
            add_favorite_cape,
            remove_favorite_cape,
            #[cfg(desktop)]
            refresh_norisk_packs,
            #[cfg(desktop)]
            refresh_standard_versions,
            #[cfg(desktop)]
            is_content_installed,
            #[cfg(desktop)]
            batch_check_content_installed,
            #[cfg(desktop)]
            check_for_group_migration_command,
            #[cfg(desktop)]
            detect_java_installations_command,
            #[cfg(desktop)]
            get_java_info_command,
            #[cfg(desktop)]
            validate_java_path_command,
            #[cfg(desktop)]
            get_worlds_for_profile,
            #[cfg(desktop)]
            get_servers_for_profile,
            #[cfg(desktop)]
            edit_servers_for_profile,
            #[cfg(desktop)]
            copy_world,
            #[cfg(desktop)]
            import_world,
            #[cfg(desktop)]
            export_world,
            ping_minecraft_server,
            #[cfg(desktop)]
            delete_world,
            #[cfg(desktop)]
            get_profile_log_files,
            #[cfg(desktop)]
            get_log_file_content,
            #[cfg(desktop)]
            list_profile_screenshots,
            #[cfg(desktop)]
            rename_profile_screenshot,
            list_launcher_logs,
            #[cfg(desktop)]
            list_crash_reports,
            #[cfg(desktop)]
            list_all_mc_logs,
            #[cfg(desktop)]
            list_process_logs,
            get_app_version,
            get_launcher_news_command,
            #[cfg(desktop)]
            check_update_available_command,
            #[cfg(desktop)]
            get_launcher_update_command,
            #[cfg(desktop)]
            download_and_install_update_command,
            #[cfg(desktop)]
            get_modrinth_tags_command,
            #[cfg(desktop)]
            clear_content_cache_command,
            #[cfg(desktop)]
            switch_modpack_version_command,
            #[cfg(desktop)]
            uninstall_content_from_profile,
            #[cfg(desktop)]
            toggle_content_from_profile,
            #[cfg(desktop)]
            toggle_contents_from_profile,
            #[cfg(desktop)]
            update_contents_from_profile,
            #[cfg(desktop)]
            find_mod_conflicts,
            #[cfg(desktop)]
            uninstall_contents_from_profile,
            #[cfg(desktop)]
            toggle_mod_updates,
            #[cfg(desktop)]
            bulk_toggle_mod_updates,
            #[cfg(desktop)]
            install_content_to_profile,
            commands::minecraft_command::get_account_skins,
            commands::minecraft_command::get_applied_skin_ids,
            commands::minecraft_command::add_skin_locally,
            commands::minecraft_command::get_base64_from_skin_source_command,
            #[cfg(desktop)]
            commands::file_command::get_image_thumbnail,
            commands::file_command::get_icon_thumbnail,
            commands::file_command::import_background_media,
            download_template_and_open_explorer,
            #[cfg(desktop)]
            get_all_profiles_and_last_played,
            #[cfg(desktop)]
            get_local_content,
            #[cfg(desktop)]
            install_local_content_to_profile,
            #[cfg(desktop)]
            detect_dropped_content,
            #[cfg(desktop)]
            import_schematics_to_profile,
            #[cfg(desktop)]
            copy_contents_to_profile,
            #[cfg(desktop)]
            switch_content_version,
            commands::minecraft_command::get_face_avatar,
            commands::minecraft_command::get_player_skin,
            commands::skin_render_command::get_cached_skin_render,
            commands::skin_render_command::store_skin_render,
            #[cfg(desktop)]
            commands::nrc_commands::discord_auth_link,
            commands::nrc_commands::discord_auth_status,
            commands::nrc_commands::discord_auth_unlink,
            #[cfg(desktop)]
            commands::nrc_commands::github_auth_link,
            commands::nrc_commands::github_auth_status,
            commands::nrc_commands::github_auth_unlink,
            #[cfg(desktop)]
            commands::nrc_commands::check_crash_log_command,
            #[cfg(desktop)]
            commands::crash_fix_command::apply_crash_fix,
            #[cfg(desktop)]
            commands::crash_fix_command::revert_crash_fix,
            commands::nrc_commands::log_message_command,
            #[cfg(desktop)]
            commands::blocked_mods_commands::set_blocked_mods_config,
            #[cfg(desktop)]
            commands::pack_rollout_commands::set_pack_rollout_config,
            #[cfg(desktop)]
            commands::pack_rollout_commands::is_pack_rollout_active,
            #[cfg(desktop)]
            commands::pack_fallback_commands::set_pack_fallback_config,
            commands::feature_flags_command::get_feature_flags,
            commands::permission_commands::refresh_permissions,
            commands::permission_commands::get_cached_permissions,
            commands::permission_commands::has_permission,
            commands::permission_commands::get_granted_permissions,
            commands::nrc_commands::get_mobile_app_token,
            commands::nrc_commands::reset_mobile_app_token,
            commands::nrc_commands::get_advent_calendar_command,
            commands::nrc_commands::claim_advent_calendar_day_command,
            commands::nrc_commands::get_owned_themes_command,
            commands::nrc_commands::get_unique_players_24h_command,
            commands::nrc_commands::get_referral_info,
            commands::nrc_commands::get_notifications,
            commands::nrc_commands::mark_all_notifications_read,
            commands::nrc_commands::mark_notification_read,
            get_capes_by_hashes,
            get_owned_vanilla_capes,
            equip_vanilla_cape,
            track_analytics_event,
            commands::analytics_command::get_system_os_info,
            commands::analytics_command::set_screen_time_tab,
            #[cfg(desktop)]
            commands::profile_command::launch_profile_with_overrides,
            #[cfg(desktop)]
            commands::profile_command::add_profile_symlink,
            #[cfg(desktop)]
            commands::profile_command::remove_profile_symlink,
            #[cfg(desktop)]
            commands::profile_command::get_profile_symlinks,
            #[cfg(desktop)]
            commands::sync_pack_command::add_dropped_sync_target,
            #[cfg(desktop)]
            commands::sync_pack_command::list_sync_seed_candidates,
            #[cfg(desktop)]
            commands::sync_pack_command::preview_profile_sync,
            #[cfg(desktop)]
            commands::sync_pack_command::get_sync_packs,
            #[cfg(desktop)]
            commands::sync_pack_command::create_sync_pack,
            #[cfg(desktop)]
            commands::sync_pack_command::update_sync_pack,
            #[cfg(desktop)]
            commands::sync_pack_command::import_sync_pack_icon,
            #[cfg(desktop)]
            commands::sync_pack_command::add_sync_pack_target,
            #[cfg(desktop)]
            commands::sync_pack_command::count_sync_pack_target_users,
            #[cfg(desktop)]
            commands::sync_pack_command::remove_sync_pack_target,
            #[cfg(desktop)]
            commands::sync_pack_command::add_content_to_sync_pack,
            #[cfg(desktop)]
            commands::sync_pack_command::remove_content_from_sync_pack,
            #[cfg(desktop)]
            commands::sync_pack_command::remove_mod_from_sync_pack,
            #[cfg(desktop)]
            commands::sync_pack_command::get_sync_pack_local_jars,
            #[cfg(desktop)]
            commands::sync_pack_command::remove_sync_pack_local_jar,
            #[cfg(desktop)]
            commands::sync_pack_command::open_sync_pack_folder,
            #[cfg(desktop)]
            commands::sync_pack_command::delete_sync_pack,
            #[cfg(desktop)]
            commands::sync_pack_command::set_profile_sync_packs,
            #[cfg(desktop)]
            commands::sync_pack_command::get_profile_sync_conflicts,
            #[cfg(desktop)]
            commands::sync_pack_command::get_profile_sync_pack_mods,
            #[cfg(desktop)]
            commands::sync_pack_command::set_profile_sync_mods_excluded,
            #[cfg(desktop)]
            commands::sync_pack_command::sync_profile_now,
            #[cfg(desktop)]
            commands::sync_pack_command::set_sync_pack_mod_enabled,
            #[cfg(desktop)]
            commands::sync_pack_command::remove_sync_pack_entries,
            #[cfg(desktop)]
            commands::sync_pack_command::set_sync_pack_mods_enabled,
            #[cfg(desktop)]
            commands::sync_pack_command::set_sync_pack_mod_version_override,
            #[cfg(desktop)]
            commands::sync_pack_command::get_sync_pack_mod_matrix,
            #[cfg(desktop)]
            commands::sync_pack_command::resolve_sync_pack_mod,
            #[cfg(desktop)]
            commands::launcher_import_command::scan_external_launchers,
            #[cfg(desktop)]
            commands::launcher_import_command::add_external_launcher_root,
            #[cfg(desktop)]
            commands::launcher_import_command::list_external_instances,
            #[cfg(desktop)]
            commands::launcher_import_command::preview_external_instance,
            #[cfg(desktop)]
            commands::launcher_import_command::import_external_instance,
            #[cfg(desktop)]
            commands::launcher_import_command::cancel_external_import,
            #[cfg(desktop)]
            commands::profile_command::get_profile_instance_path,
            #[cfg(desktop)]
            commands::profile_command::get_default_profile_path,
            get_or_download_asset_model,
            get_friends,
            get_pending_requests,
            get_friends_user,
            get_stored_friends,
            send_friend_request,
            accept_friend_request,
            deny_friend_request,
            remove_friend,
            set_online_status,
            toggle_friend_ping,
            update_privacy_setting,
            commands::live_commands::connect_live,
            commands::live_commands::disconnect_live,
            commands::live_commands::is_live_connected,
            get_or_create_chat,
            get_private_chats,
            get_chat_messages,
            get_stored_messages,
            sync_chat_messages,
            send_chat_message,
            send_chat_images,
            mark_chat_read,
            chat_capabilities,
            edit_chat_message,
            delete_chat_message,
            commands::live_commands::send_typing_indicator,
            #[cfg(desktop)]
            commands::voice_commands::voice_call,
            #[cfg(desktop)]
            commands::voice_commands::voice_call_chat,
            #[cfg(desktop)]
            commands::voice_commands::voice_join,
            #[cfg(desktop)]
            commands::voice_commands::voice_invite,
            #[cfg(desktop)]
            commands::voice_commands::voice_decline,
            #[cfg(desktop)]
            commands::voice_commands::voice_hang_up,
            #[cfg(desktop)]
            commands::voice_commands::voice_take_over,
            #[cfg(desktop)]
            commands::voice_commands::voice_set_muted,
            #[cfg(desktop)]
            commands::voice_commands::voice_set_deafened,
            #[cfg(desktop)]
            commands::voice_commands::voice_state,
            #[cfg(desktop)]
            commands::voice_commands::voice_devices,
            #[cfg(desktop)]
            commands::voice_commands::voice_set_devices,
            #[cfg(desktop)]
            commands::voice_commands::voice_tuning,
            #[cfg(desktop)]
            commands::voice_commands::voice_set_tuning,
            #[cfg(desktop)]
            commands::voice_commands::voice_peers,
            #[cfg(desktop)]
            commands::voice_commands::voice_set_peer,
            #[cfg(desktop)]
            commands::voice_commands::voice_start_mic_test,
            #[cfg(desktop)]
            commands::voice_commands::voice_stop_mic_test,
            #[cfg(desktop)]
            commands::share_commands::share_availability,
            #[cfg(desktop)]
            commands::share_commands::share_own,
            #[cfg(desktop)]
            commands::share_commands::share_sources,
            #[cfg(desktop)]
            commands::share_commands::share_thumbnail,
            #[cfg(desktop)]
            commands::share_commands::share_start,
            #[cfg(desktop)]
            commands::share_commands::share_set_quality,
            #[cfg(desktop)]
            commands::share_commands::share_stop,
            #[cfg(desktop)]
            commands::share_commands::share_watch,
            #[cfg(desktop)]
            commands::share_commands::share_unwatch,
            add_message_reaction,
            remove_message_reaction,
            #[cfg(desktop)]
            open_friends_window,
            #[cfg(desktop)]
            open_chat_window,
            #[cfg(desktop)]
            commands::deep_link_handler::confirm_auth_bridge,
            #[cfg(desktop)]
            commands::deep_link_handler::take_pending_deep_links,
            commands::mcreal_commands::mcreal_get_me,
            commands::mcreal_commands::mcreal_get_feed,
            commands::mcreal_commands::mcreal_get_post_image,
            commands::mcreal_commands::mcreal_vote_post,
            commands::mcreal_commands::mcreal_delete_post,
            commands::mcreal_commands::mcreal_get_comments,
            commands::mcreal_commands::mcreal_add_comment,
            commands::mcreal_commands::mcreal_delete_comment,
            commands::mcreal_commands::mcreal_vote_comment,
            commands::mcreal_commands::mcreal_report,
            commands::moderation_commands::report_chat_message,
            commands::moderation_commands::report_player,
            commands::moderation_commands::block_player,
            commands::moderation_commands::unblock_player,
            commands::moderation_commands::get_blocked_players,
            commands::account_deletion_commands::get_account_deletion,
            commands::account_deletion_commands::request_account_deletion,
            commands::account_deletion_commands::cancel_account_deletion,
            commands::mcreal_commands::mcreal_get_profile,
            #[cfg(desktop)]
            commands::support_command::support_request_fetch,
            #[cfg(desktop)]
            commands::support_command::support_request_prepare,
            #[cfg(desktop)]
            commands::support_command::support_request_execute_action,
            #[cfg(desktop)]
            commands::support_command::support_request_submit,
            #[cfg(desktop)]
            commands::support_command::support_request_decline,
            #[cfg(desktop)]
            commands::support_command::support_request_close,
            #[cfg(desktop)]
            commands::support_profile_command::support_request_share_profile,
            #[cfg(desktop)]
            commands::clip_commands::capture_apply_settings,
            #[cfg(desktop)]
            commands::clip_commands::capture_release_hotkeys,
            #[cfg(desktop)]
            commands::clip_commands::capture_status,
            #[cfg(desktop)]
            commands::clip_commands::capture_supported,
            commands::config_commands::webview_paints_on_cpu,
            #[cfg(desktop)]
            commands::capture_permissions::capture_permissions,
            #[cfg(desktop)]
            commands::capture_permissions::capture_open_permission_settings,
            #[cfg(desktop)]
            commands::capture_permissions::capture_reset_permissions,
            #[cfg(desktop)]
            commands::clip_commands::capture_encoder_capabilities,
            #[cfg(desktop)]
            commands::clip_commands::capture_show_overlay,
            #[cfg(desktop)]
            commands::clip_commands::capture_hide_overlay,
            #[cfg(desktop)]
            commands::clip_commands::capture_overlay_presentation,
            #[cfg(desktop)]
            commands::clip_commands::capture_notify,
            #[cfg(desktop)]
            commands::clip_commands::capture_native_toast,
            #[cfg(desktop)]
            commands::clip_commands::clip_list,
            #[cfg(desktop)]
            commands::clip_commands::clip_storage_usage,
            #[cfg(desktop)]
            commands::clip_commands::clip_delete,
            #[cfg(desktop)]
            commands::clip_commands::clip_reveal,
            #[cfg(desktop)]
            commands::clip_commands::clip_trim,
            #[cfg(desktop)]
            commands::clip_commands::clip_details,
            #[cfg(desktop)]
            commands::clip_commands::clip_set_favourite,
            #[cfg(desktop)]
            commands::clip_commands::clip_open_apps,
            #[cfg(desktop)]
            commands::clip_commands::clip_list_screens,
            #[cfg(desktop)]
            commands::clip_commands::clip_save_thumbnail,
            #[cfg(desktop)]
            commands::clip_commands::clip_media_base_url,
            #[cfg(desktop)]
            commands::clip_commands::clip_hotkey_setup,
            #[cfg(desktop)]
            commands::clip_commands::clip_hotkey_configure,
            #[cfg(desktop)]
            commands::clip_commands::clip_export_vertical,
            #[cfg(desktop)]
            commands::clip_commands::clip_export_gif,
            #[cfg(desktop)]
            commands::clip_commands::clip_prepare_preview,
            #[cfg(desktop)]
            commands::clip_commands::clip_rename,
            #[cfg(desktop)]
            commands::clip_commands::clip_open_folder,
            #[cfg(desktop)]
            commands::clip_commands::clip_open_editor,
            #[cfg(desktop)]
            commands::clip_commands::clip_editor_current,
            #[cfg(desktop)]
            commands::clip_commands::clip_editor_close,
            #[cfg(desktop)]
            commands::share::share_clip,
            #[cfg(desktop)]
            commands::share::share_screenshot,
            #[cfg(desktop)]
            commands::share::share_log,
            #[cfg(desktop)]
            commands::share::share_choices,
        ]))
        .build(tauri::generate_context!())
        .expect("error while building tauri application")
        .run(
            #[allow(unused_variables)]
            |app_handle, event| {
                #[cfg(desktop)]
                if matches!(event, tauri::RunEvent::Ready) {
                    utils::startup_failure::startup_finished();
                }
                #[cfg(desktop)]
                if let tauri::RunEvent::ExitRequested { api, code, .. } = &event {
                    if *code != Some(tauri::RESTART_EXIT_CODE)
                        && utils::main_window::hide_until_games_end(app_handle)
                    {
                        api.prevent_exit();
                        return;
                    }
                    utils::exit_guard::begin(app_handle);
                    utils::exit_guard::step("Closing the ad view", || ads::shut_down(app_handle));
                    utils::exit_guard::step("Hanging up voice", voice::service::shut_down);
                }
                if matches!(event, tauri::RunEvent::Exit) {
                    utils::exit_guard::step("Reporting screen time", utils::screen_time::report_before_exit);
                    #[cfg(desktop)]
                    utils::exit_guard::step("Installing a pending update", utils::background_updater::install_on_exit);
                }

                #[cfg(target_os = "macos")]
                if let tauri::RunEvent::Reopen { has_visible_windows: false, .. } = event {
                    utils::main_window::show(app_handle);
                }

                #[cfg(target_os = "macos")]
                if let tauri::RunEvent::ExitRequested { api, code, .. } = event {
                    use std::sync::atomic::{AtomicBool, Ordering};
                    static EXIT_READY: AtomicBool = AtomicBool::new(false);
                    static SHUTTING_DOWN: AtomicBool = AtomicBool::new(false);
                    if !EXIT_READY.load(Ordering::SeqCst) {
                        api.prevent_exit();
                        if !SHUTTING_DOWN.swap(true, Ordering::SeqCst) {
                            let app = app_handle.clone();
                            tauri::async_runtime::spawn(async move {
                                if let Ok(state) = state::State::get().await {
                                    state.capture_supervisor.finish_shutdown().await;
                                }
                                EXIT_READY.store(true, Ordering::SeqCst);
                                app.exit(code.unwrap_or(0));
                            });
                        }
                    }
                }
            },
        );
}
