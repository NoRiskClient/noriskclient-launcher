use std::path::PathBuf;

pub fn ensure_home_dir() {
    if std::env::var_os("HOME").is_some() {
        return;
    }
    if let Some(home) = app_files_dir() {
        let _ = std::fs::create_dir_all(&home);
        std::env::set_var("HOME", home);
    }
}

fn app_files_dir() -> Option<PathBuf> {
    let cmdline = std::fs::read_to_string("/proc/self/cmdline").ok()?;
    let package = cmdline.split(['\0', ':']).next().filter(|p| !p.is_empty())?;
    Some(PathBuf::from("/data/data").join(package).join("files"))
}
