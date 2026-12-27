use dashmap::DashMap;
use std::collections::HashSet;
use uuid::Uuid;

#[derive(Default)]
pub struct AcceptedMissingFiles(DashMap<Uuid, HashSet<String>>);

impl AcceptedMissingFiles {
    pub fn accept(&self, profile_id: Uuid, mods: Vec<String>) {
        self.0.entry(profile_id).or_default().extend(mods);
    }

    pub fn allow_start(&self, profile_id: Uuid, missing: &[String]) -> bool {
        missing.is_empty()
            || self.0.get(&profile_id).is_some_and(|accepted| missing.iter().all(|id| accepted.contains(id)))
    }
}
