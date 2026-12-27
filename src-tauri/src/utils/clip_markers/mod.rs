use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::{Duration, UNIX_EPOCH};

use chrono::{Days, NaiveDateTime, NaiveTime, TimeDelta, TimeZone};
use serde::{Deserialize, Serialize};

const TAIL_BYTES: u64 = 4 * 1024 * 1024;
const READ_TIMEOUT: Duration = Duration::from_secs(2);
const MAX_MARKERS: usize = 200;
const MAX_CLIP_SECONDS: f64 = 3_600.0;
const STAMP_BYTES: usize = 40;
const LONGEST_NAME: usize = 16;
const LONGEST_KILLER: usize = 64;

const CLOCK_SLACK: TimeDelta = TimeDelta::seconds(2);
const UNSTAMPED_SLACK: TimeDelta = TimeDelta::minutes(10);
const LONGEST_IDLE: TimeDelta = TimeDelta::hours(23);
const THREAD_JITTER: TimeDelta = TimeDelta::seconds(60);
const PAST_MIDNIGHT: TimeDelta = TimeDelta::hours(12);

const DEATHS: [&str; 2] = [include_str!("deaths_en.txt"), include_str!("deaths_de.txt")];
const ADVANCEMENTS: [&str; 8] = [
    "{1} has made the advancement {3}",
    "{1} has completed the challenge {3}",
    "{1} has reached the goal {3}",
    "{1} has just earned the achievement {3}",
    "{1} hat den Fortschritt {3} erzielt",
    "{1} hat den Fortschritt {3} erreicht",
    "{1} hat das Ziel {3} erreicht",
    "{1} hat die Aufgabe {3} erledigt",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MarkerKind {
    Death,
    Kill,
    Advancement,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClipMarker {
    pub kind: MarkerKind,
    pub at_seconds: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Recorded {
    pub start_ms: i64,
    pub end_ms: i64,
}

impl Recorded {
    pub fn until(end_ms: i64, seconds: f64) -> Option<Self> {
        if !seconds.is_finite() || seconds <= 0.0 || seconds > MAX_CLIP_SECONDS {
            return None;
        }
        let start_ms = end_ms.checked_sub((seconds * 1_000.0) as i64)?;
        (start_ms > 0).then_some(Self { start_ms, end_ms })
    }
}

#[derive(Debug, Default, PartialEq)]
pub struct Found {
    pub since_ms: Option<i64>,
    pub markers: Vec<ClipMarker>,
}

pub struct Texts {
    name: String,
    deaths: Vec<&'static str>,
}

impl Texts {
    pub fn of(player: &str) -> Option<Self> {
        if !player_name(player) {
            return None;
        }
        let mut deaths: Vec<&str> = DEATHS.iter().flat_map(|texts| texts.lines()).collect();
        deaths.sort_by_key(|text| std::cmp::Reverse(text.len()));
        Some(Self { name: player.to_string(), deaths })
    }

    pub fn read(&self, message: &str) -> Option<(MarkerKind, Option<String>)> {
        if !message.contains(&self.name) {
            return None;
        }
        let me = |text: &str| text == self.name;
        let death = |hole: char, text: &str| match hole {
            '1' => me(text),
            '2' => !text.is_empty() && text.chars().count() <= LONGEST_KILLER,
            _ => bracketed(text).is_some(),
        };
        let kill = |hole: char, text: &str| match hole {
            '1' => player_name(text),
            '2' => me(text),
            _ => bracketed(text).is_some(),
        };
        let label = |found: Option<&str>| found.and_then(short_label);

        let begins = message.split(' ').next().unwrap_or_default();
        if !player_name(begins) {
            return None;
        }
        let mine = me(begins);

        let mut deaths = self.deaths.iter().filter(|text| mine || !text.starts_with("{1}"));
        if let Some(killer) = deaths.find_map(|text| fits(text, message, '2', &death)) {
            return Some((MarkerKind::Death, label(killer)));
        }
        let mut kills = self.deaths.iter().filter(|text| text.contains("{2}"));
        if let Some(victim) = kills.find_map(|text| fits(text, message, '1', &kill)) {
            return Some((MarkerKind::Kill, label(victim)));
        }
        let title = ADVANCEMENTS.iter().find_map(|text| fits(text, message, '3', &death))?;
        Some((MarkerKind::Advancement, label(title.and_then(bracketed))))
    }
}

fn player_name(text: &str) -> bool {
    let plain = |c: char| c.is_ascii_alphanumeric() || c == '_';
    !text.is_empty() && text.len() <= LONGEST_NAME && text.chars().all(plain)
}

fn bracketed(text: &str) -> Option<&str> {
    text.strip_prefix('[')?.strip_suffix(']').filter(|inner| !inner.is_empty())
}

fn fits<'a>(
    text: &str,
    message: &'a str,
    wanted: char,
    accepts: &impl Fn(char, &str) -> bool,
) -> Option<Option<&'a str>> {
    let Some((before, after)) = text.split_once('{') else {
        return (text == message).then_some(None);
    };
    let message = message.strip_prefix(before)?;
    let (hole, after) = after.split_once('}')?;
    let hole = hole.chars().next()?;
    let next = after.split('{').next().unwrap_or_default();
    let attempt = |end: usize| {
        let (part, rest) = message.split_at(end);
        if !accepts(hole, part) {
            return None;
        }
        let found = fits(after, rest, wanted, accepts)?;
        Some(if hole == wanted { Some(part) } else { found })
    };
    if next.is_empty() {
        return attempt(message.len());
    }
    message.match_indices(next).find_map(|(end, _)| attempt(end))
}

fn short_label(text: &str) -> Option<String> {
    let text = text.trim();
    let plain = |c: char| c.is_alphanumeric() || " _-'!?,.".contains(c);
    let fits = !text.is_empty() && text.chars().count() <= 32 && text.chars().all(plain);
    fits.then(|| text.to_string())
}

fn decoded(line: &[u8]) -> String {
    match std::str::from_utf8(line) {
        Ok(text) => text.to_string(),
        Err(_) => line.iter().map(|byte| char::from(*byte)).collect(),
    }
}

fn plain_line(line: &[u8]) -> std::borrow::Cow<'_, [u8]> {
    if !line.contains(&0x1b) {
        return line.into();
    }
    let mut out = Vec::with_capacity(line.len());
    let mut rest = line.iter().copied();
    while let Some(byte) = rest.next() {
        if byte != 0x1b {
            out.push(byte);
            continue;
        }
        rest.by_ref().find(u8::is_ascii_alphabetic);
    }
    out.into()
}

fn stamp(line: &[u8]) -> Option<(NaiveTime, &[u8])> {
    let inner = line.strip_prefix(b"[")?;
    let close = inner.iter().take(STAMP_BYTES).position(|byte| *byte == b']')?;
    let rest = inner[close + 1..].strip_prefix(b" [")?;
    let clock = inner[..close].rsplit(|byte| *byte == b' ').next()?;
    let clock = std::str::from_utf8(clock).ok()?;
    let time = NaiveTime::parse_from_str(&clock.replace(',', "."), "%H:%M:%S%.f").ok()?;
    Some((time, rest))
}

fn chat(rest: &[u8]) -> Option<String> {
    const TAG: &[u8] = b"[CHAT] ";
    let at = rest.windows(TAG.len()).position(|part| part == TAG)?;
    let origin = std::str::from_utf8(&rest[..at]).ok()?;
    let origin = origin.strip_suffix("[System] ").unwrap_or(origin);
    let (thread, logger) = origin.split_once(']')?;
    if !thread.contains('/') || !(logger.ends_with(": ") || logger == " (Minecraft) ") {
        return None;
    }
    if logger.matches(": ").count() > 1 {
        return None;
    }
    let text = decoded(&rest[at + TAG.len()..]);
    let mut plain = String::with_capacity(text.len());
    let mut letters = text.chars();
    while let Some(letter) = letters.next() {
        if letter == '§' {
            letters.next();
        } else {
            plain.push(letter);
        }
    }
    Some(plain.trim_end().to_string())
}

fn latest_with(time: NaiveTime, until: NaiveDateTime) -> Option<NaiveDateTime> {
    let same_day = until.date().and_time(time);
    if same_day <= until {
        return Some(same_day);
    }
    until.date().checked_sub_days(Days::new(1)).map(|day| day.and_time(time))
}

pub fn find<Tz: TimeZone>(
    log: &[u8],
    written_ms: i64,
    now_ms: i64,
    recorded: Recorded,
    texts: &Texts,
    zone: &Tz,
) -> Found {
    let mut found = Found::default();
    let local = |ms: i64| zone.timestamp_millis_opt(ms).single().map(|at| at.naive_local());
    let (Some(now), Some(written)) = (local(now_ms), local(written_ms)) else {
        return found;
    };

    let mut later: Option<NaiveDateTime> = None;
    for line in log.rsplit(|byte| *byte == b'\n') {
        let line = plain_line(line);
        let Some((time, rest)) = stamp(&line) else {
            continue;
        };
        let at = match later {
            None => {
                let Some(last) = latest_with(time, now + CLOCK_SLACK) else {
                    break;
                };
                if last < written - UNSTAMPED_SLACK || last > written + LONGEST_IDLE {
                    break;
                }
                last
            }
            Some(later) => {
                let same_day = later.date().and_time(time);
                let ahead = same_day - later;
                if ahead <= THREAD_JITTER {
                    same_day
                } else if ahead >= PAST_MIDNIGHT {
                    match latest_with(time, later) {
                        Some(earlier) => earlier,
                        None => break,
                    }
                } else {
                    break;
                }
            }
        };
        later = Some(at);

        let Some(at_ms) = zone.from_local_datetime(&at).single().map(|at| at.timestamp_millis()) else {
            continue;
        };
        found.since_ms = Some(at_ms);
        if at_ms < recorded.start_ms - THREAD_JITTER.num_milliseconds() {
            break;
        }
        if at_ms < recorded.start_ms || at_ms > recorded.end_ms || found.markers.len() >= MAX_MARKERS {
            continue;
        }
        if let Some((kind, label)) = chat(rest).and_then(|message| texts.read(&message)) {
            found.markers.push(ClipMarker {
                kind,
                at_seconds: (at_ms - recorded.start_ms) as f64 / 1_000.0,
                label,
            });
        }
    }

    found.markers.reverse();
    found.markers.sort_by(|a, b| a.at_seconds.total_cmp(&b.at_seconds));
    found
}

pub fn read_tail(path: &Path, limit: u64) -> std::io::Result<(Vec<u8>, i64)> {
    if !std::fs::metadata(path)?.is_file() {
        return Err(std::io::ErrorKind::InvalidInput.into());
    }
    let mut file = std::fs::File::open(path)?;
    let metadata = file.metadata()?;
    let written = metadata.modified()?.duration_since(UNIX_EPOCH).unwrap_or_default();
    let skipped = metadata.len().saturating_sub(limit);
    file.seek(SeekFrom::Start(skipped))?;
    let mut tail = Vec::new();
    file.take(limit).read_to_end(&mut tail)?;
    if skipped > 0 {
        let first_whole = tail.iter().position(|byte| *byte == b'\n').map_or(tail.len(), |end| end + 1);
        tail.drain(..first_whole);
    }
    Ok((tail, written.as_millis() as i64))
}

pub fn search<Tz: TimeZone>(
    logs: &[PathBuf],
    now_ms: i64,
    recorded: Recorded,
    player: &str,
    zone: &Tz,
) -> Vec<ClipMarker> {
    let Some(texts) = Texts::of(player) else {
        return Vec::new();
    };
    let mut best = Found::default();
    for path in logs {
        let (tail, written_ms) = match read_tail(path, TAIL_BYTES) {
            Ok(read) => read,
            Err(e) => {
                log::debug!("No clip markers from {}: {e}", path.display());
                continue;
            }
        };
        let found = find(&tail, written_ms, now_ms, recorded, &texts, zone);
        let Some(since) = found.since_ms else {
            continue;
        };
        if best.since_ms.is_none_or(|earliest| since < earliest) {
            best = found;
        }
        if since <= recorded.start_ms {
            break;
        }
    }
    best.markers
}

pub async fn of_clip(pid: Option<u32>, manifest: &norisk_ipc::ClipManifest) -> Vec<ClipMarker> {
    let recorded = manifest
        .ended_at_ms
        .and_then(|end| Recorded::until(end, f64::from(manifest.duration_seconds)));
    let (Some(pid), Some(recorded)) = (pid, recorded) else {
        return Vec::new();
    };
    let looking = async move {
        let state = crate::state::State::get().await.ok()?;
        let game = state
            .process_manager
            .list_processes()
            .await
            .into_iter()
            .find(|process| process.pid == pid)?;
        let player = game.account_name?;
        let mut logs = Vec::new();
        if let Some(session) = game.log_session_id {
            let dir = crate::utils::log_archive::archive_root().join(session);
            logs.push(dir.join(crate::utils::log_archive::SESSION_LOG_FILE));
        }
        if let Ok(instance) = state.profile_manager.get_profile_instance_path(game.profile_id).await {
            logs.push(instance.join("logs").join("latest.log"));
        }
        tokio::task::spawn_blocking(move || {
            search(&logs, chrono::Utc::now().timestamp_millis(), recorded, &player, &chrono::Local)
        })
        .await
        .ok()
    };
    match tokio::time::timeout(READ_TIMEOUT, looking).await {
        Ok(markers) => markers.unwrap_or_default(),
        Err(_) => {
            log::warn!("Looking for clip markers took too long");
            Vec::new()
        }
    }
}
