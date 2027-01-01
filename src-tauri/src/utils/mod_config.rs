use std::fs::File;
use std::io::{Cursor, Read, Seek};
use std::path::{Path, PathBuf};

use serde_json::Value;
use zip::ZipArchive;

use crate::error::{AppError, Result};
use crate::integrations::fabric_manifest::FabricManifest;
use crate::state::profile_state::ModLoader;
use crate::utils::file_utils::write_atomic_sync;
use crate::utils::import_safety::safe_relative_path;
use crate::utils::mod_icon::MOD_METADATA_FILES;
use crate::utils::path_utils::to_forward_slashes;
use crate::utils::symlink_utils::is_link;

const CONFIG_EXTENSIONS: [&str; 12] = [
    "json", "json5", "jsonc", "toml", "properties", "cfg", "conf", "hocon", "ini", "txt", "yml", "yaml",
];
const GENERIC_NAME_ENDINGS: [&str; 8] = [
    "client", "common", "config", "mixins", "options", "server", "settings", "startup",
];
const MAX_CONFIG_BYTES: u64 = 1024 * 1024;
const MAX_METADATA_BYTES: u64 = 1024 * 1024;
const MAX_NESTED_JAR_BYTES: u64 = 64 * 1024 * 1024;
const MAX_NESTED_JAR_DEPTH: usize = 3;
const MAX_CONFIG_FILES: usize = 200;
const MAX_CONFIG_DEPTH: usize = 4;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DeclaredMod {
    pub id: String,
    pub version: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ModLinks {
    pub provides: Vec<String>,
    pub requires: Vec<String>,
}

pub fn declared_mod_ids(metadata_file: &str, content: &str) -> Vec<String> {
    match metadata_file {
        "fabric.mod.json" => json_id(content, &["id"]),
        "quilt.mod.json" => json_id(content, &["quilt_loader", "id"]),
        _ => toml_mod_ids(content),
    }
}

fn json_id(content: &str, keys: &[&str]) -> Vec<String> {
    let Ok(root) = serde_json::from_str::<Value>(content) else {
        return Vec::new();
    };
    keys.iter()
        .try_fold(&root, |node, key| node.get(key))
        .and_then(Value::as_str)
        .map(|id| vec![id.to_string()])
        .unwrap_or_default()
}

fn toml_mod_ids(content: &str) -> Vec<String> {
    toml_mods(content).into_iter().map(|declared| declared.id).collect()
}

fn toml_mods(content: &str) -> Vec<DeclaredMod> {
    let mut in_mods = false;
    let mut mods: Vec<DeclaredMod> = Vec::new();
    for line in content.lines().map(|line| line.split('#').next().unwrap_or_default().trim()) {
        if line.starts_with('[') {
            in_mods = line.replace(' ', "") == "[[mods]]";
            if in_mods {
                mods.push(DeclaredMod::default());
            }
            continue;
        }
        let (Some((key, value)), Some(current)) = (line.split_once('='), mods.last_mut()) else {
            continue;
        };
        let value = || value.trim().trim_matches(|c| c == '"' || c == '\'').to_string();
        match key.trim() {
            "modId" if in_mods => current.id = value(),
            "version" if in_mods => current.version = value(),
            _ => {}
        }
    }
    mods.retain(|declared| !declared.id.is_empty());
    mods
}

fn toml_required_ids(content: &str) -> Vec<String> {
    let mut dependencies: Vec<(String, bool)> = Vec::new();
    let mut in_dependency = false;
    for line in content.lines().map(|line| line.split('#').next().unwrap_or_default().trim()) {
        if line.starts_with('[') {
            in_dependency = line.replace(' ', "").starts_with("[[dependencies.");
            if in_dependency {
                dependencies.push((String::new(), true));
            }
            continue;
        }
        let (true, Some((key, value)), Some((id, required))) =
            (in_dependency, line.split_once('='), dependencies.last_mut())
        else {
            continue;
        };
        let value = value.trim().trim_matches(|c| c == '"' || c == '\'');
        match key.trim() {
            "modId" => *id = value.to_string(),
            "mandatory" => *required &= value == "true",
            "type" => *required &= value.eq_ignore_ascii_case("required"),
            "side" => *required &= !value.eq_ignore_ascii_case("server"),
            _ => {}
        }
    }
    dependencies.into_iter().filter(|(id, required)| *required && !id.is_empty()).map(|(id, _)| id).collect()
}

fn declared_links(metadata_file: &str, content: &str) -> ModLinks {
    match metadata_file {
        "fabric.mod.json" => FabricManifest::parse(content).map(FabricManifest::into_links).unwrap_or_default(),
        _ => ModLinks {
            provides: declared_mod_ids(metadata_file, content),
            requires: toml_required_ids(content),
        },
    }
}

fn metadata_files_for(loader: ModLoader) -> &'static [&'static str] {
    match loader {
        ModLoader::Forge => &["META-INF/mods.toml", "fabric.mod.json"],
        ModLoader::NeoForge => &["META-INF/neoforge.mods.toml", "META-INF/mods.toml", "fabric.mod.json"],
        _ => &["fabric.mod.json"],
    }
}

pub fn belongs_to_mod(entry_stem: &str, mod_id: &str) -> bool {
    let id = name_words(mod_id).concat();
    let mut words = name_words(entry_stem);
    while !words.is_empty() && !id.is_empty() {
        if words.concat() == id {
            return true;
        }
        if !words.last().is_some_and(|word| GENERIC_NAME_ENDINGS.contains(&word.as_str())) {
            return false;
        }
        words.pop();
    }
    false
}

fn name_words(name: &str) -> Vec<String> {
    name.split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(str::to_lowercase)
        .collect()
}

fn open_jar(jar: &Path) -> Result<Option<ZipArchive<File>>> {
    let file = match File::open(jar) {
        Ok(file) => file,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(AppError::Io(e)),
    };
    ZipArchive::new(file)
        .map(Some)
        .map_err(|e| AppError::ArchiveReadError(format!("{}: {e}", jar.display())))
}

fn read_metadata<R: Read + Seek>(archive: &mut ZipArchive<R>, metadata_file: &str) -> Result<Option<String>> {
    let Ok(entry) = archive.by_name(metadata_file) else {
        return Ok(None);
    };
    let mut bytes = Vec::new();
    entry.take(MAX_METADATA_BYTES).read_to_end(&mut bytes).map_err(AppError::Io)?;
    Ok(Some(String::from_utf8_lossy(&bytes).into_owned()))
}

pub fn read_mod_ids(jar: &Path) -> Result<Vec<String>> {
    let Some(mut archive) = open_jar(jar)? else {
        return Ok(Vec::new());
    };
    let mut ids = Vec::new();
    for metadata_file in MOD_METADATA_FILES {
        let Some(content) = read_metadata(&mut archive, metadata_file)? else {
            continue;
        };
        for id in declared_mod_ids(metadata_file, &content) {
            if !ids.contains(&id) {
                ids.push(id);
            }
        }
    }
    Ok(ids)
}

pub fn read_mod_links(jar: &Path, loader: ModLoader) -> Result<ModLinks> {
    let Some(mut archive) = open_jar(jar)? else {
        return Ok(ModLinks::default());
    };
    links_in(&mut archive, loader, MAX_NESTED_JAR_DEPTH)
}

fn links_in<R: Read + Seek>(archive: &mut ZipArchive<R>, loader: ModLoader, depth: usize) -> Result<ModLinks> {
    let mut links = ModLinks::default();
    for metadata_file in metadata_files_for(loader) {
        if let Some(content) = read_metadata(archive, metadata_file)? {
            links = declared_links(metadata_file, &content);
            break;
        }
    }
    if depth == 0 {
        return Ok(links);
    }
    let nested: Vec<String> = archive.file_names().filter(|name| name.ends_with(".jar")).map(str::to_string).collect();
    for name in nested {
        links.provides.extend(nested_ids(archive, &name, loader, depth - 1).unwrap_or_default());
    }
    Ok(links)
}

fn nested_ids<R: Read + Seek>(archive: &mut ZipArchive<R>, name: &str, loader: ModLoader, depth: usize) -> Option<Vec<String>> {
    let entry = archive.by_name(name).ok()?;
    let mut bytes = Vec::new();
    entry.take(MAX_NESTED_JAR_BYTES).read_to_end(&mut bytes).ok()?;
    let mut nested = ZipArchive::new(Cursor::new(bytes)).ok()?;
    Some(links_in(&mut nested, loader, depth).ok()?.provides)
}

pub fn read_toml_mods(jar: &Path, metadata_file: &str) -> Result<Vec<DeclaredMod>> {
    let Some(mut archive) = open_jar(jar)? else {
        return Ok(Vec::new());
    };
    let content = read_metadata(&mut archive, metadata_file)?;
    Ok(content.map(|content| toml_mods(&content)).unwrap_or_default())
}

pub fn list_config_files(config_dir: &Path, mod_ids: &[String]) -> Result<Vec<String>> {
    let entries = match std::fs::read_dir(config_dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(AppError::Io(e)),
    };
    let mut files = Vec::new();
    for path in entries.flatten().map(|entry| entry.path()) {
        let stem = path.file_stem().unwrap_or_default().to_string_lossy();
        if mod_ids.iter().any(|id| belongs_to_mod(&stem, id)) {
            collect_config_files(&path, MAX_CONFIG_DEPTH, &mut files);
        }
    }
    let mut relative: Vec<String> = files
        .iter()
        .filter_map(|file| file.strip_prefix(config_dir).ok())
        .map(|file| to_forward_slashes(&file.to_string_lossy()))
        .collect();
    relative.sort();
    Ok(relative)
}

fn collect_config_files(path: &Path, depth: usize, files: &mut Vec<PathBuf>) {
    let Ok(metadata) = std::fs::symlink_metadata(path) else {
        return;
    };
    if files.len() >= MAX_CONFIG_FILES || is_link(&metadata) {
        return;
    }
    if metadata.is_file() {
        if is_config_file(path) && metadata.len() <= MAX_CONFIG_BYTES {
            files.push(path.to_path_buf());
        }
        return;
    }
    if depth == 0 {
        return;
    }
    let Ok(entries) = std::fs::read_dir(path) else {
        return;
    };
    for entry in entries.flatten() {
        collect_config_files(&entry.path(), depth - 1, files);
    }
}

fn is_config_file(path: &Path) -> bool {
    path.extension()
        .map(|extension| extension.to_string_lossy().to_lowercase())
        .is_some_and(|extension| CONFIG_EXTENSIONS.contains(&extension.as_str()))
}

fn resolve_config_file(config_dir: &Path, relative: &str) -> Result<PathBuf> {
    let root = config_dir.canonicalize().map_err(AppError::Io)?;
    let file = root.join(safe_relative_path(relative)?).canonicalize().map_err(AppError::Io)?;
    if !file.starts_with(&root) || !is_config_file(&file) {
        return Err(AppError::Other(format!("'{relative}' is not a settings file of this profile")));
    }
    Ok(file)
}

fn read_text(file: &Path) -> Result<String> {
    if std::fs::metadata(file).map_err(AppError::Io)?.len() > MAX_CONFIG_BYTES {
        return Err(AppError::Other("The file is too large to edit here".to_string()));
    }
    std::fs::read_to_string(file).map_err(AppError::Io)
}

pub fn read_config_file(config_dir: &Path, relative: &str) -> Result<String> {
    Ok(read_text(&resolve_config_file(config_dir, relative)?)?.replace("\r\n", "\n"))
}

pub fn write_config_file(config_dir: &Path, relative: &str, previous: &str, content: &str) -> Result<()> {
    let file = resolve_config_file(config_dir, relative)?;
    let current = read_text(&file)?;
    if current.replace("\r\n", "\n") != previous {
        return Err(AppError::Other(
            "The file was changed by another program in the meantime. Open it again to see the new content.".to_string(),
        ));
    }
    let content = if current.contains("\r\n") { content.replace('\n', "\r\n") } else { content.to_string() };
    write_atomic_sync(&file, content.as_bytes())
}
