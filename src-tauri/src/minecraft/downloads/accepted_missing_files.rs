use dashmap::DashMap;
use std::collections::HashSet;
use uuid::Uuid;

#[derive(Default)]
pub struct AcceptedMissingFiles(DashMap<Uuid, HashSet<String>>);

impl AcceptedMissingFiles {
    pub fn accept(&self, profile_id: Uuid, mods: Vec<String>) {
        self.0.entry(profile_id).or_default().extend(mods);
    }

    pub fn of(&self, profile_id: Uuid) -> HashSet<String> {
        self.0.get(&profile_id).map(|accepted| accepted.clone()).unwrap_or_default()
    }
}
