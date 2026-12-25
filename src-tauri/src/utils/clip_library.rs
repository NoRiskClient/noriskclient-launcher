use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use serde::{Deserialize, Serialize};

#[cfg(not(any(test, feature = "test-api")))]
use crate::config::{ProjectDirsExt, LAUNCHER_DIRECTORY};
use crate::error::{AppError, Result};
use crate::utils::clip_markers::ClipMarker;
use crate::utils::file_names::{plain, rename_beside};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClipEntry {
    pub path: PathBuf,
    pub name: String,
    pub size_bytes: u64,
    pub created_at: i64,
    pub duration_seconds: Option<f32>,
    pub game: Option<String>,
    pub server: Option<String>,
    pub thumbnail: Option<PathBuf>,
    pub favourite: bool,
    pub managed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StorageUsage {
    pub used_bytes: u64,
    /// `0` when no limit is set.
    pub limit_bytes: u64,
    pub clip_count: usize,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClipDetails {
    pub duration_seconds: f32,
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub peak_step_ms: u32,
    pub audio_tracks: Vec<ClipAudioTrack>,
    #[serde(default)]
    pub game: Option<String>,
    #[serde(default)]
    pub server: Option<String>,
    #[serde(default)]
    pub favourite: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub markers: Vec<ClipMarker>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClipAudioTrack {
    pub label: String,
    pub stream: u32,
    pub adjustable: bool,
    pub peaks: Vec<u8>,
}

impl From<&norisk_ipc::ClipManifest> for ClipDetails {
    fn from(manifest: &norisk_ipc::ClipManifest) -> Self {
        Self {
            duration_seconds: manifest.duration_seconds,
            width: manifest.width,
            height: manifest.height,
            fps: manifest.fps,
            peak_step_ms: norisk_ipc::PEAK_STEP_MS,
            game: None,
            server: None,
            favourite: false,
            markers: Vec::new(),
            audio_tracks: manifest
                .audio_tracks
                .iter()
                .map(|track| ClipAudioTrack {
                    label: track.label.clone(),
                    stream: track.stream,
                    adjustable: track.adjustable,
                    peaks: track.peaks.clone(),
                })
                .collect(),
        }
    }
}

impl ClipDetails {
    fn recorded(&self) -> bool {
        self.width > 0 && self.height > 0
    }

    pub fn sliced(&self, start_seconds: f64, end_seconds: f64) -> Self {
        let step = self.peak_step_ms.max(1) as f64 / 1_000.0;
        let from = (start_seconds.max(0.0) / step).floor() as usize;
        let to = (end_seconds.max(0.0) / step).ceil() as usize;

        let mut merged: Vec<u8> = Vec::new();
        for track in &self.audio_tracks {
            if self.audio_tracks.len() > 1 && !track.adjustable {
                continue;
            }
            let slice = track.peaks.get(from..to.min(track.peaks.len())).unwrap_or(&[]);
            if merged.len() < slice.len() {
                merged.resize(slice.len(), 0);
            }
            for (into, value) in merged.iter_mut().zip(slice) {
                *into = (*into).max(*value);
            }
        }

        Self {
            duration_seconds: (end_seconds - start_seconds).max(0.0) as f32,
            width: self.width,
            height: self.height,
            fps: self.fps,
            peak_step_ms: self.peak_step_ms,
            game: self.game.clone(),
            server: self.server.clone(),
            favourite: self.favourite,
            markers: self
                .markers
                .iter()
                .filter(|marker| marker.at_seconds >= start_seconds && marker.at_seconds <= end_seconds)
                .map(|marker| ClipMarker {
                    at_seconds: marker.at_seconds - start_seconds,
                    ..marker.clone()
                })
                .collect(),
            audio_tracks: if merged.is_empty() {
                Vec::new()
            } else {
                vec![ClipAudioTrack {
                    label: "Mix".to_string(),
                    stream: 0,
                    adjustable: false,
                    peaks: merged,
                }]
            },
        }
    }
}

pub fn meta_dir() -> PathBuf {
    #[cfg(any(test, feature = "test-api"))]
    {
        return std::env::temp_dir().join("nrc-clip-meta-test");
    }

    #[cfg(not(any(test, feature = "test-api")))]
    LAUNCHER_DIRECTORY.root_dir().join("clip-meta")
}

fn meta_name(clip: &Path, print: u32) -> String {
    let stem = clip
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_else(|| "clip".to_string());

    format!("{stem}-{print:08x}")
}

fn resolved(clip: &Path) -> PathBuf {
    plain(clip.canonicalize().unwrap_or_else(|_| clip.to_path_buf()))
}

fn fingerprint(clip: &Path) -> u32 {
    hashed(&plain(clip.to_path_buf()).to_string_lossy())
}

fn unc_fingerprint(clip: &Path) -> Option<u32> {
    let text = clip.to_str()?;
    let share = text.strip_prefix("\\\\").filter(|rest| !rest.starts_with("?\\"))?;
    Some(hashed(&format!("\\\\?\\UNC\\{share}")))
}

fn hashed(text: &str) -> u32 {
    let text = text.to_lowercase();

    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in text.as_bytes() {
        hash ^= *byte as u64;
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    (hash ^ (hash >> 32)) as u32
}

pub fn meta_path(clip: &Path, extension: &str) -> PathBuf {
    meta_path_with(clip, fingerprint(clip), extension)
}

fn meta_path_with(clip: &Path, print: u32, extension: &str) -> PathBuf {
    meta_dir().join(format!("{}.{extension}", meta_name(clip, print)))
}

pub fn thumbnail_path(clip: &Path) -> PathBuf {
    meta_path(&resolved(clip), "thumb.jpg")
}

pub fn write_thumbnail(dir: &Path, clip: &Path, jpeg: &[u8]) -> Result<PathBuf> {
    let clip = guard_inside(dir, clip)?;

    if jpeg.len() > MAX_THUMBNAIL_BYTES {
        return Err(AppError::Other(format!(
            "that still is {} KB, which is more than a thumbnail should ever be",
            jpeg.len() / 1024
        )));
    }
    if !jpeg.starts_with(&[0xFF, 0xD8]) {
        return Err(AppError::Other("that is not a JPEG".into()));
    }

    ensure_meta_dir()?;
    let path = thumbnail_path(&clip);
    std::fs::write(&path, jpeg)
        .map_err(|e| AppError::Other(format!("could not write {}: {e}", path.display())))?;
    Ok(plain(path))
}

pub const MAX_THUMBNAIL_BYTES: usize = 2 * 1024 * 1024;

pub fn details_path(clip: &Path) -> PathBuf {
    meta_path(&resolved(clip), "nrc.json")
}

pub const MAX_DRAFT_BYTES: usize = 1024 * 1024;

pub const DRAFT_SHELTER: Duration = Duration::from_secs(30 * 24 * 60 * 60);

pub fn draft_path(clip: &Path) -> PathBuf {
    meta_path(&resolved(clip), "draft.json")
}

pub fn write_draft(dir: &Path, clip: &Path, draft: &serde_json::Value) -> Result<()> {
    let clip = guard_inside(dir, clip)?;
    let json = serde_json::to_vec(draft)
        .map_err(|e| AppError::Other(format!("could not describe the draft: {e}")))?;
    if json.len() > MAX_DRAFT_BYTES {
        return Err(AppError::Other(format!(
            "that draft is {} KB, which is more than an edit should ever be",
            json.len() / 1024
        )));
    }

    ensure_meta_dir()?;
    let path = draft_path(&clip);
    let part = path.with_extension("json.part");
    std::fs::write(&part, json)
        .and_then(|()| std::fs::rename(&part, &path))
        .map_err(|e| AppError::Other(format!("could not write {}: {e}", path.display())))
}

pub fn read_draft(dir: &Path, clip: &Path) -> Result<Option<serde_json::Value>> {
    let path = draft_path(&guard_inside(dir, clip)?);
    let bytes = match std::fs::read(&path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(AppError::Other(format!("could not read {}: {e}", path.display()))),
    };
    match serde_json::from_slice(&bytes) {
        Ok(draft) => Ok(Some(draft)),
        Err(e) => {
            log::warn!("Ignoring an unreadable {}: {e}", path.display());
            Ok(None)
        }
    }
}

pub fn forget_draft(dir: &Path, clip: &Path) -> Result<()> {
    let path = draft_path(&guard_inside(dir, clip)?);
    match std::fs::remove_file(&path) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
            Err(AppError::Other(format!("could not remove {}: {e}", path.display())))
        }
        _ => Ok(()),
    }
}

fn has_recent_draft(clip: &Path) -> bool {
    std::fs::metadata(draft_path(clip))
        .and_then(|metadata| metadata.modified())
        .is_ok_and(|edited| edited.elapsed().map_or(true, |age| age < DRAFT_SHELTER))
}

pub fn adopt_folder(dir: &Path, previous: &Path) {
    let Ok(entries) = std::fs::read_dir(resolved(dir)) else {
        return;
    };
    let previous = resolved(previous);
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("mp4")) {
            continue;
        }
        let Some(name) = path.file_name() else {
            continue;
        };
        adopt_sidecars(&resolved(&path), fingerprint(&previous.join(name)));
    }
}

fn adopt_sidecars(clip: &Path, earlier: u32) {
    if earlier == fingerprint(clip) {
        return;
    }
    for extension in ["nrc.json", "thumb.jpg", "draft.json"] {
        let target = meta_path(clip, extension);
        let old = meta_path_with(clip, earlier, extension);
        if target.exists() || !old.exists() {
            continue;
        }
        if let Err(e) = std::fs::rename(&old, &target) {
            log::warn!("Could not move {} to {}: {e}", old.display(), target.display());
        }
    }
}

pub fn tidy_clip_folder(dir: &Path) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let canonical = resolved(dir);

    let mut moved = 0;
    for entry in entries.filter_map(|entry| entry.ok()) {
        let path = entry.path();
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if !name.ends_with(".nrc.json") && !name.ends_with(".thumb.jpg") {
            continue;
        }

        let (stem, extension) = match name.strip_suffix(".nrc.json") {
            Some(stem) => (stem, "nrc.json"),
            None => (name.trim_end_matches(".thumb.jpg"), "thumb.jpg"),
        };
        let target = meta_path(&canonical.join(format!("{stem}.mp4")), extension);

        if std::fs::create_dir_all(meta_dir()).is_err() {
            return;
        }
        let done = if target.exists() {
            std::fs::remove_file(&path).is_ok()
        } else {
            std::fs::rename(&path, &target).is_ok()
        };
        if done {
            moved += 1;
        }
    }

    if moved > 0 {
        log::info!("Moved {moved} leftover file(s) out of the clip folder");
    }
}

pub fn write_details(clip: &Path, details: &ClipDetails) -> Result<()> {
    let path = details_path(clip);
    ensure_meta_dir()?;
    let json = serde_json::to_vec(details)
        .map_err(|e| AppError::Other(format!("could not describe {}: {e}", clip.display())))?;
    std::fs::write(&path, json)
        .map_err(|e| AppError::Other(format!("could not write {}: {e}", path.display())))
}

fn ensure_meta_dir() -> Result<()> {
    let dir = meta_dir();
    std::fs::create_dir_all(&dir)
        .map_err(|e| AppError::Other(format!("could not create {}: {e}", dir.display())))
}

pub fn read_details(clip: &Path) -> Option<ClipDetails> {
    read_details_at(&details_path(clip))
}

fn read_details_at(path: &Path) -> Option<ClipDetails> {
    let bytes = std::fs::read(path).ok()?;
    match serde_json::from_slice(&bytes) {
        Ok(details) => Some(details),
        Err(e) => {
            log::warn!("Ignoring an unreadable {}: {e}", path.display());
            None
        }
    }
}

pub fn list(dir: &Path) -> Result<Vec<ClipEntry>> {
    let given = dir;
    let dir = resolved(given);
    let earlier = Some(given).filter(|given| fingerprint(given) != fingerprint(&dir));
    let entries = match std::fs::read_dir(&dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => {
            return Err(AppError::Other(format!(
                "could not read the clip folder {}: {e}",
                dir.display()
            )))
        }
    };

    let mut clips: Vec<ClipEntry> = entries
        .filter_map(|entry| entry.ok())
        .filter_map(|entry| {
            let path = entry.path();
            if !path.extension()?.to_str()?.eq_ignore_ascii_case("mp4") {
                return None;
            }
            let metadata = entry.metadata().ok()?;
            if !metadata.is_file() {
                return None;
            }
            if let Some(earlier) = earlier {
                adopt_sidecars(&path, fingerprint(&earlier.join(entry.file_name())));
            }
            if let Some(earlier) = unc_fingerprint(&path) {
                adopt_sidecars(&path, earlier);
            }
            let details = read_details_at(&meta_path(&path, "nrc.json"));
            let thumbnail = Some(meta_path(&path, "thumb.jpg")).filter(|thumb| thumb.exists());
            Some(ClipEntry {
                managed: details.as_ref().is_some_and(ClipDetails::recorded),
                name: path.file_stem()?.to_string_lossy().into_owned(),
                size_bytes: metadata.len(),
                created_at: metadata
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok())
                    .map(|d| d.as_secs() as i64)
                    .unwrap_or(0),
                duration_seconds: details
                    .as_ref()
                    .map(|d| d.duration_seconds)
                    .filter(|seconds| *seconds > 0.0),
                favourite: details.as_ref().is_some_and(|d| d.favourite),
                game: details.as_ref().and_then(|d| d.game.clone()),
                server: details.as_ref().and_then(|d| d.server.clone()),
                thumbnail,
                path,
            })
        })
        .collect();

    clips.sort_by(|a, b| b.created_at.cmp(&a.created_at));
    Ok(clips)
}

pub fn guard_inside(dir: &Path, path: &Path) -> Result<PathBuf> {
    let dir = dir
        .canonicalize()
        .map_err(|e| AppError::Other(format!("clip folder is unreadable: {e}")))?;
    let path = path
        .canonicalize()
        .map_err(|e| AppError::Other(format!("that clip no longer exists: {e}")))?;

    if !path.starts_with(&dir) {
        return Err(AppError::Other(
            "refusing to touch a file outside the clip folder".into(),
        ));
    }
    if path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        != Some("mp4".into())
    {
        return Err(AppError::Other("that is not a clip".into()));
    }

    Ok(path)
}

pub fn resolve_clip(dir: &Path, path: &Path) -> Result<PathBuf> {
    guard_inside(dir, path).map(plain)
}

pub fn delete(dir: &Path, path: &Path) -> Result<()> {
    let path = guard_inside(dir, path)?;

    std::fs::remove_file(&path)
        .map_err(|e| AppError::Other(format!("could not delete {}: {e}", path.display())))?;

    forget_details(&path);
    Ok(())
}

pub fn forget_details(clip: &Path) {
    for path in [details_path(clip), thumbnail_path(clip), draft_path(clip)] {
        match std::fs::remove_file(&path) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => log::warn!("Could not remove {}: {e}", path.display()),
        }
    }
}

pub fn set_favourite(dir: &Path, path: &Path, favourite: bool) -> Result<()> {
    let path = guard_inside(dir, path)?;
    let mut details = read_details(&path).unwrap_or_default();
    if details.favourite == favourite {
        return Ok(());
    }
    details.favourite = favourite;
    write_details(&path, &details)
}

pub fn rename(dir: &Path, path: &Path, name: &str) -> Result<PathBuf> {
    let source = guard_inside(dir, path)?;
    let destination = rename_beside(dir, &source, name)?;
    if plain(source.clone()) == destination {
        return Ok(destination);
    }

    for beside in [details_path, thumbnail_path, draft_path] {
        let from = beside(&source);
        if !from.exists() {
            continue;
        }
        if let Err(e) = std::fs::rename(&from, beside(&destination)) {
            log::warn!("Renamed the clip but not {}: {e}", from.display());
        }
    }

    Ok(destination)
}

fn gif_bytes(dir: &Path) -> u64 {
    let Ok(entries) = std::fs::read_dir(resolved(dir)) else {
        return 0;
    };
    entries
        .filter_map(|entry| entry.ok())
        .filter(|entry| {
            entry
                .path()
                .extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("gif"))
        })
        .filter_map(|entry| entry.metadata().ok())
        .filter(|metadata| metadata.is_file())
        .map(|metadata| metadata.len())
        .sum()
}

pub fn usage(dir: &Path, limit_gb: u32) -> Result<StorageUsage> {
    let clips = list(dir)?;
    Ok(StorageUsage {
        used_bytes: clips.iter().map(|c| c.size_bytes).sum::<u64>() + gif_bytes(dir),
        limit_bytes: limit_gb as u64 * 1024 * 1024 * 1024,
        clip_count: clips.len(),
    })
}

#[derive(Debug, Default, PartialEq)]
pub struct Cleanup {
    pub remove: Vec<PathBuf>,
    pub spared: usize,
    pub over_by: u64,
}

pub fn same_name(a: &Path, b: &Path) -> bool {
    a.file_name()
        .zip(b.file_name())
        .is_some_and(|(a, b)| a.eq_ignore_ascii_case(b))
}

pub fn cleanup_plan(clips: &[ClipEntry], limit: u64, keep: &[PathBuf]) -> Cleanup {
    let mut total: u64 = clips.iter().map(|c| c.size_bytes).sum();
    if total <= limit {
        return Cleanup::default();
    }

    let mut plan = Cleanup::default();
    for clip in clips.iter().rev() {
        if total <= limit {
            break;
        }
        if clip.favourite || !clip.managed || keep.iter().any(|kept| same_name(kept, &clip.path)) {
            plan.spared += 1;
            continue;
        }
        total -= clip.size_bytes.min(total);
        plan.remove.push(clip.path.clone());
    }

    plan.over_by = total.saturating_sub(limit);
    plan
}

pub fn enforce_limit(dir: &Path, limit_gb: u32, keep: &[PathBuf]) -> Result<Vec<PathBuf>> {
    if limit_gb == 0 {
        return Ok(Vec::new());
    }
    enforce_bytes(dir, limit_gb as u64 * 1024 * 1024 * 1024, keep, limit_gb)
}

pub fn enforce_bytes(dir: &Path, limit: u64, keep: &[PathBuf], limit_gb: u32) -> Result<Vec<PathBuf>> {
    let mut keep = keep.to_vec();
    keep.extend(sources_in_use());
    let limit = limit.saturating_sub(gif_bytes(dir));

    let clips = list(dir)?;
    keep.extend(
        clips
            .iter()
            .filter(|clip| has_recent_draft(&clip.path))
            .map(|clip| clip.path.clone()),
    );

    let plan = cleanup_plan(&clips, limit, &keep);
    let mut removed = Vec::new();

    for path in plan.remove {
        match std::fs::remove_file(&path) {
            Ok(()) => {
                forget_details(&path);
                removed.push(path);
            }
            Err(e) => {
                log::warn!(
                    "Could not delete {} while enforcing the storage limit: {e}",
                    path.display()
                );
            }
        }
    }

    if !removed.is_empty() {
        log::info!(
            "Storage limit of {limit_gb} GB reached: deleted {} old clip(s)",
            removed.len()
        );
    }
    if plan.over_by > 0 {
        log::warn!(
            "Still {} MB over the {limit_gb} GB limit; {} file(s) were left alone \
             because they are favourites, have an unfinished edit or were not written by the launcher",
            plan.over_by / 1024 / 1024,
            plan.spared,
        );
    }
    Ok(removed)
}

pub fn shaped_destination(
    dir: &Path,
    source: &Path,
    shape: norisk_ipc::ClipShape,
) -> Result<PathBuf> {
    let suffix = match shape {
        norisk_ipc::ClipShape::Vertical => "_vertical",
        norisk_ipc::ClipShape::Square => "_square",
        norisk_ipc::ClipShape::Wide => "_wide",
        norisk_ipc::ClipShape::Original => "_edited",
    };
    beside(dir, source, suffix, "mp4")
}

pub fn trimmed_destination(dir: &Path, source: &Path) -> Result<PathBuf> {
    beside(dir, source, "_trimmed", "mp4")
}

pub fn gif_destination(dir: &Path, source: &Path) -> Result<PathBuf> {
    beside(dir, source, "", "gif")
}

fn beside(dir: &Path, source: &Path, suffix: &str, extension: &str) -> Result<PathBuf> {
    let source = guard_inside(dir, source)?;
    let dir = dir
        .canonicalize()
        .map_err(|e| AppError::Other(format!("clip folder is unreadable: {e}")))?;

    let stem = source
        .file_stem()
        .and_then(|s| s.to_str())
        .ok_or_else(|| AppError::Other("that clip has no usable name".into()))?;

    let base = unsuffixed(stem, suffix);
    let reserved_for = plain(source.clone());
    let mut pending = PENDING.lock().unwrap_or_else(|poison| poison.into_inner());

    for attempt in 0..1000 {
        let name = if attempt == 0 {
            format!("{base}{suffix}.{extension}")
        } else {
            format!("{base}{suffix}{}.{extension}", attempt + 1)
        };
        let candidate = plain(dir.join(name));
        let key = reservation(&candidate);
        if !candidate.exists() && !pending.contains_key(&key) {
            pending.insert(key, reserved_for);
            return Ok(candidate);
        }
    }

    Err(AppError::Other(format!(
        "there are already a thousand {} versions of this clip",
        if suffix.is_empty() { extension } else { suffix.trim_start_matches('_') },
    )))
}

fn unsuffixed<'a>(stem: &'a str, suffix: &str) -> &'a str {
    if suffix.is_empty() {
        return stem;
    }
    stem.trim_end_matches(|c: char| c.is_ascii_digit())
        .strip_suffix(suffix)
        .filter(|base| !base.is_empty())
        .unwrap_or(stem)
}

static PENDING: std::sync::Mutex<std::collections::BTreeMap<String, PathBuf>> =
    std::sync::Mutex::new(std::collections::BTreeMap::new());

fn sources_in_use() -> Vec<PathBuf> {
    PENDING
        .lock()
        .unwrap_or_else(|poison| poison.into_inner())
        .values()
        .cloned()
        .collect()
}

pub fn describe_export(exported: &norisk_ipc::ExportedClip) -> ClipDetails {
    let source = read_details(&exported.source);
    ClipDetails {
        duration_seconds: exported.duration_seconds as f32,
        width: exported.width,
        height: exported.height,
        fps: source.as_ref().map_or(0, |details| details.fps),
        peak_step_ms: norisk_ipc::PEAK_STEP_MS,
        audio_tracks: Vec::new(),
        game: source.as_ref().and_then(|details| details.game.clone()),
        server: source.and_then(|details| details.server),
        favourite: false,
        markers: Vec::new(),
    }
}

fn reservation(destination: &Path) -> String {
    plain(destination.to_path_buf()).to_string_lossy().to_lowercase()
}

pub fn release_destination(destination: &Path) {
    PENDING
        .lock()
        .unwrap_or_else(|poison| poison.into_inner())
        .remove(&reservation(destination));
}

pub fn release_all_destinations() {
    PENDING
        .lock()
        .unwrap_or_else(|poison| poison.into_inner())
        .clear();
}
