use noriskclient_launcher_v3_lib::minecraft::run_pre_launch_hook;

#[test]
fn a_missing_program_names_the_hook_and_where_to_change_it() {
    let error = run_pre_launch_hook("nrc-missing-program --now", &std::env::temp_dir())
        .unwrap_err()
        .to_string();

    assert!(error.contains("Pre-launch hook \"nrc-missing-program\""), "{error}");
    assert!(error.contains("Settings > Advanced > Game Hooks"), "{error}");
}

#[cfg(unix)]
#[test]
fn a_hook_runs_with_its_arguments_in_the_game_folder() {
    let folder = tempfile::tempdir().unwrap();

    run_pre_launch_hook("touch first second", folder.path()).unwrap();

    assert!(folder.path().join("first").exists());
    assert!(folder.path().join("second").exists());
}

#[cfg(unix)]
#[test]
fn a_failing_hook_reports_its_exit_code() {
    let error = run_pre_launch_hook("false", &std::env::temp_dir()).unwrap_err().to_string();

    assert!(error.contains("exit code: 1"), "{error}");
}

#[cfg(windows)]
#[test]
fn the_example_shown_on_windows_starts() {
    run_pre_launch_hook("cmd /c echo Starting game...", &std::env::temp_dir()).unwrap();
}
