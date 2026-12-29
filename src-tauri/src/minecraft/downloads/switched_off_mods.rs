use crate::state::profile_state::Mod;
use crate::utils::export_utils::{mod_file_name, DISABLED_SUFFIX};
use log::{info, warn};
use std::collections::HashSet;
use std::path::PathBuf;
use tokio::fs;

pub fn jar_names(mods: &[Mod]) -> HashSet<String> {
    let names: HashSet<String> = mods.iter().filter_map(mod_file_name).collect();
    names
        .iter()
        .filter_map(|name| name.strip_suffix(DISABLED_SUFFIX))
        .filter(|name| !names.contains(*name))
        .map(str::to_string)
        .collect()
}

pub async fn put_aside(mods: &[Mod], mod_dirs: &[PathBuf]) {
    for name in jar_names(mods) {
        for dir in mod_dirs {
            let jar = dir.join(&name);
            if !jar.is_file() {
                continue;
            }
            match fs::rename(&jar, dir.join(format!("{name}{DISABLED_SUFFIX}"))).await {
                Ok(()) => info!("Switched off {}: its mod is off in the profile", jar.display()),
                Err(e) => warn!("Could not switch off {}: {}", jar.display(), e),
            }
        }
    }
}
