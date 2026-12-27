use crate::minecraft::downloads::mod_resolver::{is_newer, TargetMod};
use crate::utils::mod_config::{read_mod_ids, read_toml_mods};
use std::collections::{HashMap, HashSet};

struct ModIds {
    filename: String,
    ids: Vec<String>,
}

impl ModIds {
    fn of(target: &TargetMod) -> Self {
        Self {
            filename: target.filename.clone(),
            ids: read_mod_ids(&target.cache_path).unwrap_or_default(),
        }
    }

    fn covers(&self, other: &ModIds) -> bool {
        !other.ids.is_empty() && other.ids.iter().all(|id| self.ids.contains(id))
    }
}

pub fn find_shadowed(
    mods: &HashMap<String, TargetMod>,
    shared_keys: &HashSet<String>,
    own_keys: &HashSet<String>,
) -> HashMap<String, String> {
    let shared: Vec<_> = shared_keys
        .difference(own_keys)
        .filter_map(|key| Some((key, mods.get(key)?)))
        .collect();
    if shared.is_empty() {
        return HashMap::new();
    }

    let own: Vec<ModIds> = own_keys
        .iter()
        .filter_map(|key| mods.get(key))
        .map(ModIds::of)
        .collect();
    shared
        .into_iter()
        .filter_map(|(key, target)| {
            let shared_ids = ModIds::of(target);
            let winner = own.iter().find(|own| own.covers(&shared_ids))?;
            Some((key.clone(), winner.filename.clone()))
        })
        .collect()
}

const FORGE_METADATA_FILES: [&str; 2] = ["META-INF/neoforge.mods.toml", "META-INF/mods.toml"];

struct ModCopy<'a> {
    key: &'a String,
    filename: &'a String,
    version: String,
}

impl ModCopy<'_> {
    fn replaces(&self, other: &ModCopy) -> bool {
        if self.version == other.version {
            return self.key < other.key;
        }
        is_newer(&self.version, &other.version)
    }
}

pub fn find_older_copies(
    mods: &HashMap<String, TargetMod>,
    keys: &HashSet<String>,
) -> HashMap<String, String> {
    let mut copies: HashMap<(&str, Vec<String>), Vec<ModCopy>> = HashMap::new();
    for (key, target) in keys.iter().filter_map(|key| mods.get_key_value(key)) {
        for metadata_file in FORGE_METADATA_FILES {
            let mut declared = read_toml_mods(&target.cache_path, metadata_file).unwrap_or_default();
            if declared.is_empty() {
                continue;
            }
            declared.sort_by(|a, b| a.id.cmp(&b.id));
            let version = declared[0].version.clone();
            if !version.starts_with(|c: char| c.is_ascii_alphanumeric()) {
                break;
            }
            let ids = declared.into_iter().map(|declared| declared.id).collect();
            let copy = ModCopy { key, filename: &target.filename, version };
            copies.entry((metadata_file, ids)).or_default().push(copy);
            break;
        }
    }

    copies
        .values()
        .flat_map(|copies| {
            let newest = copies
                .iter()
                .find(|copy| copies.iter().all(|other| other.key == copy.key || copy.replaces(other)));
            copies.iter().filter_map(move |copy| {
                let newest = newest.filter(|newest| newest.key != copy.key)?;
                Some((copy.key.clone(), newest.filename.clone()))
            })
        })
        .collect()
}
