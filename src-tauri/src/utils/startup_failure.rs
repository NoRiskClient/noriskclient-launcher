use crate::error::AppError;

pub fn message(error: &AppError) -> String {
    let mut parts = vec![
        "The NoRisk Launcher could not start.".to_string(),
        error.to_string(),
    ];
    parts.extend(advice(error).map(str::to_string));
    parts.push("Support: https://discord.norisk.gg".to_string());
    parts.join("\n\n")
}

fn advice(error: &AppError) -> Option<&'static str> {
    if error.is_database_failure() {
        return Some(concat!(
            "If that does not help:\n",
            "\"Reset database and restart\" keeps the old database as ",
            "app.db.broken.<time> and restores your profiles from ",
            "profiles.json.migrated."
        ));
    }
    matches!(error, AppError::FileAccess { .. }).then_some(concat!(
        "Check that your user may read and write this file and that no other ",
        "program, such as an antivirus or OneDrive, blocks it. Then start again."
    ))
}
