use crate::minecraft::downloads::mod_resolver::TargetMod;
use crate::utils::mod_config::read_mod_ids;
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
