use serde::Deserialize;
use std::collections::HashMap;

use super::forge_install_profile::{ForgeDataEntry, ForgeProcessor};
use super::neo_forge_meta::NeoForgeLibrary;

#[derive(Debug, Deserialize)]
pub struct NeoForgeInstallProfile {
    pub data: HashMap<String, ForgeDataEntry>,
    pub processors: Vec<ForgeProcessor>,
    pub libraries: Vec<NeoForgeLibrary>,
}
