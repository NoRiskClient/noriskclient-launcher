use noriskclient_launcher_v3_lib::error::AppError;
use noriskclient_launcher_v3_lib::utils::file_utils::read_file_content_lossy;
use noriskclient_launcher_v3_lib::utils::startup_failure::message;

const RESET: &str = "Reset database and restart";

#[tokio::test]
async fn a_file_that_cannot_be_read_is_named_and_offers_no_database_reset() {
    let dir = tempfile::tempdir().unwrap();
    let unreadable = dir.path().join("accounts.json");
    std::fs::create_dir(&unreadable).unwrap();

    let error = read_file_content_lossy(&unreadable).await.unwrap_err();
    let shown = message(&error);

    assert!(shown.contains(&unreadable.display().to_string()), "{shown}");
    assert!(!error.is_database_failure());
    assert!(!shown.contains(RESET), "{shown}");
}

#[test]
fn a_broken_database_still_offers_the_reset() {
    for error in [
        AppError::DatabaseUnavailable("Its database could not be opened".to_string()),
        AppError::Database(sqlx::Error::PoolClosed),
    ] {
        assert!(error.is_database_failure());
        assert!(message(&error).contains(RESET));
    }
}

#[test]
fn a_window_that_cannot_be_created_is_named_and_offers_no_database_reset() {
    let error = AppError::MainWindow(tauri::Error::WindowNotFound);
    let shown = message(&error);

    assert!(shown.contains("The main window could not be created"), "{shown}");
    assert!(!shown.contains(RESET), "{shown}");
}
