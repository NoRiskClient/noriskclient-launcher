use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

use flate2::read::GzDecoder;
use once_cell::sync::Lazy;
use regex::Regex;
use serde::{Deserialize, Serialize};

use crate::utils::bounded_log_writer::ROTATED_BACKUP_COUNT;
use crate::utils::security_utils::{mask_sensitive_data, masking_can_create};

pub const MAX_ROWS_PER_REQUEST: u32 = 2_000;
const CHECKPOINT_STRIDE: usize = 128;
const MAX_OPEN_VIEWS: usize = 8;
const HEAD_BYTES: usize = 256;
const GZ_CHECKSUM_BYTES: usize = 8;
const MASK_BATCH_LINES: usize = 64;
const LEVEL_NAMES: [&str; 6] = ["ERROR", "WARN", "INFO", "DEBUG", "TRACE", "UNKNOWN"];
const INFO: u8 = 2;
const UNKNOWN: u8 = 5;

#[derive(Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct LogViewFilter {
    pub levels: Vec<String>,
    pub search: String,
    #[serde(default)]
    pub from_line: u64,
}

#[derive(Serialize, Debug, Clone, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LogViewStatus {
    pub generation: u64,
    pub first: u64,
    pub total: u64,
    pub lines: u64,
    pub line_end: u64,
}

#[derive(Serialize, Debug, Clone, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LogViewRow {
    pub row: u64,
    pub level: String,
    pub text: String,
}

#[derive(Serialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub struct LogViewRows {
    pub status: LogViewStatus,
    pub rows: Vec<LogViewRow>,
}

pub fn log_view_status(path: &Path, filter: &LogViewFilter) -> io::Result<LogViewStatus> {
    with_view(path, filter, |view| Ok(view.status()))
}

pub fn log_view_rows(
    path: &Path,
    filter: &LogViewFilter,
    start: u64,
    count: u32,
) -> io::Result<LogViewRows> {
    with_view(path, filter, |view| {
        let status = view.status();
        let begin = start.max(status.first);
        let end = start
            .saturating_add(count.min(MAX_ROWS_PER_REQUEST) as u64)
            .min(status.total);
        let rows = view.fetch(begin, end)?;
        Ok(LogViewRows { status, rows })
    })
}

pub fn log_view_text(
    path: &Path,
    filter: &LogViewFilter,
    start: u64,
    end: u64,
    max_bytes: u64,
) -> io::Result<String> {
    with_view(path, filter, |view| {
        let status = view.status();
        let begin = start.max(status.first);
        let mut cursor = end.saturating_add(1).min(status.total);
        let mut kept: Vec<String> = Vec::new();
        let mut size = 0u64;
        while cursor > begin {
            let chunk_start = cursor
                .saturating_sub(MAX_ROWS_PER_REQUEST as u64)
                .max(begin);
            for row in view.fetch(chunk_start, cursor)?.into_iter().rev() {
                let added = row.text.len() as u64 + u64::from(!kept.is_empty());
                if size + added > max_bytes {
                    kept.reverse();
                    return Ok(kept.join("\n"));
                }
                size += added;
                kept.push(row.text);
            }
            cursor = chunk_start;
        }
        kept.reverse();
        Ok(kept.join("\n"))
    })
}

type SharedView = Arc<Mutex<LogView>>;

static VIEWS: Lazy<Mutex<Vec<(PathBuf, SharedView)>>> = Lazy::new(|| Mutex::new(Vec::new()));
static NEXT_GENERATION: AtomicU64 = AtomicU64::new(1);

fn with_view<T>(
    path: &Path,
    filter: &LogViewFilter,
    f: impl FnOnce(&mut LogView) -> io::Result<T>,
) -> io::Result<T> {
    let shared = {
        let mut views = VIEWS.lock().unwrap_or_else(|e| e.into_inner());
        let shared = match views.iter().position(|(p, _)| p == path) {
            Some(index) => views.remove(index).1,
            None => Arc::new(Mutex::new(LogView::new(path.to_path_buf()))),
        };
        views.insert(0, (path.to_path_buf(), shared.clone()));
        views.truncate(MAX_OPEN_VIEWS);
        shared
    };
    let mut view = shared.lock().unwrap_or_else(|e| e.into_inner());
    view.refresh(CompiledFilter::new(filter))?;
    f(&mut view)
}

#[derive(Clone, PartialEq, Eq)]
struct CompiledFilter {
    levels: u8,
    search: String,
    search_needs_mask: bool,
    from_line: u64,
}

impl CompiledFilter {
    fn new(filter: &LogViewFilter) -> Self {
        let levels = filter
            .levels
            .iter()
            .filter_map(|name| LEVEL_NAMES.iter().position(|l| l.eq_ignore_ascii_case(name)))
            .fold(0u8, |mask, index| mask | (1 << index));
        let search = filter.search.to_lowercase();
        Self {
            levels,
            search_needs_mask: !search.is_empty() && masking_can_create(&search),
            search,
            from_line: filter.from_line,
        }
    }

    fn accepts_without_text(&self, line: u64, level: u8) -> bool {
        line >= self.from_line && self.levels & (1 << level) != 0
    }

    fn collect(
        &self,
        first_line: u64,
        levels: &[u8],
        data: &[u8],
        complete: bool,
        skip_below: u64,
        out: &mut Vec<u64>,
    ) {
        let mut scratch = String::new();
        let mut pending: Vec<(u64, String)> = Vec::new();
        let mut line = first_line;
        let mut levels = levels.iter();
        for_each_line(data, complete, |_, text| {
            let level = *levels.next().expect("a level for every indexed line");
            if line >= skip_below && self.accepts_without_text(line, level) {
                if self.search.is_empty() {
                    out.push(line);
                } else {
                    let raw = String::from_utf8_lossy(text);
                    if self.search_needs_mask || contains_lowercase(&raw, &self.search, &mut scratch) {
                        pending.push((line, raw.into_owned()));
                    }
                }
            }
            line += 1;
        });
        self.search_candidates(&pending, out);
    }

    fn search_candidates(&self, candidates: &[(u64, String)], out: &mut Vec<u64>) {
        let threads = std::thread::available_parallelism().map_or(1, |n| n.get());
        let per_thread = candidates.len().div_ceil(threads).max(MASK_BATCH_LINES);
        std::thread::scope(|scope| {
            let workers: Vec<_> = candidates
                .chunks(per_thread)
                .map(|part| {
                    scope.spawn(move || {
                        let mut found = Vec::new();
                        let mut scratch = String::new();
                        for batch in part.chunks(MASK_BATCH_LINES) {
                            self.search_masked(batch, &mut scratch, &mut found);
                        }
                        found
                    })
                })
                .collect();
            for worker in workers {
                out.extend(worker.join().expect("log search worker"));
            }
        });
    }

    fn search_masked(&self, lines: &[(u64, String)], scratch: &mut String, out: &mut Vec<u64>) {
        let joined = lines.iter().map(|(_, text)| text.as_str()).collect::<Vec<_>>().join("\n");
        let masked = mask_sensitive_data(&joined);
        if masked == joined || lines.len() == 1 {
            out.extend(
                masked
                    .split('\n')
                    .zip(lines)
                    .filter(|(text, _)| contains_lowercase(text, &self.search, scratch))
                    .map(|(_, (line, _))| *line),
            );
            return;
        }
        let (older, newer) = lines.split_at(lines.len() / 2);
        self.search_masked(older, scratch, out);
        self.search_masked(newer, scratch, out);
    }
}

fn contains_lowercase(text: &str, needle: &str, scratch: &mut String) -> bool {
    if text.is_ascii() {
        scratch.clear();
        scratch.push_str(text);
        scratch.make_ascii_lowercase();
        scratch.contains(needle)
    } else {
        text.to_lowercase().contains(needle)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Fingerprint {
    len: u64,
    modified: Option<SystemTime>,
    checksum: [u8; GZ_CHECKSUM_BYTES],
}

impl Fingerprint {
    fn of_gz(path: &Path) -> io::Result<Self> {
        let mut file = File::open(path)?;
        let meta = file.metadata()?;
        let mut checksum = [0; GZ_CHECKSUM_BYTES];
        file.seek(SeekFrom::End(-(GZ_CHECKSUM_BYTES as i64)))?;
        file.read_exact(&mut checksum)?;
        Ok(Self {
            len: meta.len(),
            modified: meta.modified().ok(),
            checksum,
        })
    }
}

struct Segment {
    gz: Option<(u32, Fingerprint)>,
    first_line: u64,
    levels: Vec<u8>,
    checkpoints: Vec<u64>,
    bytes: u64,
    hash: u64,
    end_level: u8,
}

impl Segment {
    fn new(gz: Option<(u32, Fingerprint)>, first_line: u64, start_level: u8) -> Self {
        Self {
            gz,
            first_line,
            levels: Vec::new(),
            checkpoints: Vec::new(),
            bytes: 0,
            hash: FNV_OFFSET,
            end_level: start_level,
        }
    }

    fn end_line(&self) -> u64 {
        self.first_line + self.levels.len() as u64
    }
}

struct LogView {
    path: PathBuf,
    generation: u64,
    segments: Vec<Segment>,
    head: Vec<u8>,
    filter: Option<CompiledFilter>,
    matches: Vec<u64>,
    base_row: u64,
    cache: Option<(PathBuf, Fingerprint, Arc<Vec<u8>>)>,
}

impl LogView {
    fn new(path: PathBuf) -> Self {
        Self {
            path,
            generation: 0,
            segments: Vec::new(),
            head: Vec::new(),
            filter: None,
            matches: Vec::new(),
            base_row: 0,
            cache: None,
        }
    }

    fn status(&self) -> LogViewStatus {
        LogViewStatus {
            generation: self.generation,
            first: self.base_row,
            total: self.base_row + self.matches.len() as u64,
            lines: self.segments.iter().map(|s| s.levels.len() as u64).sum(),
            line_end: self.segments.last().map_or(0, Segment::end_line),
        }
    }

    fn gz_path(&self, index: u32) -> PathBuf {
        PathBuf::from(format!("{}.{}.gz", self.path.display(), index))
    }

    fn refresh(&mut self, filter: CompiledFilter) -> io::Result<()> {
        let gz_now = self.list_gz();
        let live_len = std::fs::metadata(&self.path).ok().map(|m| m.len());
        let filter_changed = self.filter.as_ref() != Some(&filter);
        let rolling = live_len.is_none()
            || gz_now.iter().rev().map(|(index, _)| *index).ne(1..=gz_now.len() as u32)
            || (self.generation != 0 && self.gz_indexed().ne(gz_now.iter().copied()) && self.live_not_rotated_yet());
        if rolling && self.generation != 0 {
            if filter_changed && !self.segments.is_empty() {
                return Err(io::Error::new(io::ErrorKind::Interrupted, "log is rotating"));
            }
            if !filter_changed {
                return Ok(());
            }
        }
        self.filter = Some(filter);

        let continued = self.generation != 0
            && live_len.is_some()
            && self.segments.last().is_some_and(|s| s.gz.is_none())
            && self.try_continue(&gz_now, live_len.unwrap_or(0))?;
        if !continued {
            return self.rebuild(&gz_now, live_len.is_some());
        }
        if filter_changed {
            self.rebuild_matches()?;
            self.generation = NEXT_GENERATION.fetch_add(1, Ordering::Relaxed);
        }
        Ok(())
    }

    fn list_gz(&self) -> Vec<(u32, Fingerprint)> {
        (1..=ROTATED_BACKUP_COUNT)
            .rev()
            .filter_map(|index| Some((index, Fingerprint::of_gz(&self.gz_path(index)).ok()?)))
            .collect()
    }

    fn try_continue(&mut self, gz_now: &[(u32, Fingerprint)], live_len: u64) -> io::Result<bool> {
        let gz_before: Vec<(u32, Fingerprint)> = self.gz_indexed().collect();
        if gz_before == gz_now {
            let live_bytes = self.segments.last().map_or(0, |s| s.bytes);
            if live_len < live_bytes || !self.head_unchanged()? {
                return Ok(false);
            }
            let live = self.segments.len() - 1;
            self.extend_live(live)?;
            return Ok(true);
        }
        let shift = match gz_before.last() {
            Some((newest, fingerprint)) => match gz_now.iter().find(|(_, f)| f == fingerprint) {
                Some((index, _)) if index > newest => index - newest,
                _ => return Ok(false),
            },
            None => match gz_now.first() {
                Some((oldest, _)) => *oldest,
                None => return Ok(false),
            },
        };
        self.apply_rotation(shift, gz_now)
    }

    fn gz_indexed(&self) -> impl Iterator<Item = (u32, Fingerprint)> + '_ {
        self.segments.iter().filter_map(|s| s.gz)
    }

    fn live_not_rotated_yet(&self) -> bool {
        let Some(live) = self.segments.last().filter(|s| s.gz.is_none() && s.bytes > 0) else {
            return false;
        };
        read_range(&self.path, 0, live.bytes)
            .is_ok_and(|data| data.len() as u64 == live.bytes && fnv(FNV_OFFSET, &data) == live.hash)
    }

    fn head_unchanged(&self) -> io::Result<bool> {
        let current = read_range(&self.path, 0, self.head.len() as u64)?;
        Ok(current == self.head)
    }

    fn apply_rotation(&mut self, shift: u32, gz_now: &[(u32, Fingerprint)]) -> io::Result<bool> {
        let find = |index: u32| gz_now.iter().find(|(i, _)| *i == index).map(|(_, f)| *f);
        for segment in &self.segments {
            if let Some((index, fingerprint)) = segment.gz {
                let moved = index + shift;
                if moved <= ROTATED_BACKUP_COUNT && find(moved) != Some(fingerprint) {
                    return Ok(false);
                }
            }
        }
        let Some(old_live_fingerprint) = find(shift) else {
            return Ok(false);
        };

        let live = self.segments.len() - 1;
        let old_live = &self.segments[live];
        let (known_lines, known_bytes, known_hash) = (old_live.end_line(), old_live.bytes, old_live.hash);
        let first_line = old_live.first_line;
        let start_level = if live == 0 { INFO } else { self.segments[live - 1].end_level };
        let data = self.gz_bytes(shift, old_live_fingerprint)?;
        if (data.len() as u64) < known_bytes
            || fnv(FNV_OFFSET, &data[..known_bytes as usize]) != known_hash
        {
            return Ok(false);
        }
        let mut reindexed = Segment::new(Some((shift, old_live_fingerprint)), first_line, start_level);
        self.index(&mut reindexed, &data, true, known_lines);
        self.segments[live] = reindexed;

        for segment in &mut self.segments[..live] {
            if let Some((index, fingerprint)) = segment.gz {
                segment.gz = Some((index + shift, fingerprint));
            }
        }
        let dropped = self
            .segments
            .iter()
            .take_while(|s| s.gz.is_some_and(|(index, _)| index > ROTATED_BACKUP_COUNT))
            .count();
        self.segments.drain(..dropped);
        if let Some(first) = self.segments.first() {
            let gone = self.matches.partition_point(|line| *line < first.first_line);
            self.matches.drain(..gone);
            self.base_row += gone as u64;
        }

        for index in (1..shift).rev() {
            let Some(fingerprint) = find(index) else {
                return Ok(false);
            };
            self.push_gz(index, fingerprint)?;
        }
        self.push_live()?;
        Ok(true)
    }

    fn rebuild(&mut self, gz_now: &[(u32, Fingerprint)], has_live: bool) -> io::Result<()> {
        self.generation = NEXT_GENERATION.fetch_add(1, Ordering::Relaxed);
        self.segments.clear();
        self.matches.clear();
        self.base_row = 0;
        self.head.clear();
        if !has_live {
            return Ok(());
        }
        for (index, fingerprint) in gz_now {
            self.push_gz(*index, *fingerprint)?;
        }
        self.push_live()
    }

    fn next_segment(&self, gz: Option<(u32, Fingerprint)>) -> Segment {
        let (first_line, level) = self
            .segments
            .last()
            .map_or((0, INFO), |s| (s.end_line(), s.end_level));
        Segment::new(gz, first_line, level)
    }

    fn push_gz(&mut self, index: u32, fingerprint: Fingerprint) -> io::Result<()> {
        let data = self.gz_bytes(index, fingerprint)?;
        let mut segment = self.next_segment(Some((index, fingerprint)));
        self.index(&mut segment, &data, true, 0);
        self.segments.push(segment);
        Ok(())
    }

    fn push_live(&mut self) -> io::Result<()> {
        let segment = self.next_segment(None);
        self.segments.push(segment);
        self.head = read_range(&self.path, 0, HEAD_BYTES as u64)?;
        self.extend_live(self.segments.len() - 1)
    }

    fn extend_live(&mut self, live: usize) -> io::Result<()> {
        let data = read_range(&self.path, self.segments[live].bytes, u64::MAX)?;
        let mut segment = std::mem::replace(&mut self.segments[live], Segment::new(None, 0, INFO));
        self.index(&mut segment, &data, false, 0);
        self.segments[live] = segment;
        if self.head.len() < HEAD_BYTES {
            self.head = read_range(&self.path, 0, HEAD_BYTES as u64)?;
        }
        Ok(())
    }

    fn index(&mut self, segment: &mut Segment, data: &[u8], complete: bool, match_from: u64) {
        let known = segment.levels.len();
        index_lines(segment, data, complete);
        if let Some(filter) = &self.filter {
            let first = segment.first_line + known as u64;
            filter.collect(first, &segment.levels[known..], data, complete, match_from, &mut self.matches);
        }
    }

    fn rebuild_matches(&mut self) -> io::Result<()> {
        let Some(filter) = self.filter.clone() else {
            return Ok(());
        };
        let mut matches = Vec::new();
        for position in 0..self.segments.len() {
            let segment = &self.segments[position];
            if filter.search.is_empty() {
                matches.extend(
                    (segment.first_line..)
                        .zip(&segment.levels)
                        .filter(|(line, level)| filter.accepts_without_text(*line, **level))
                        .map(|(line, _)| line),
                );
                continue;
            }
            let wanted = segment
                .levels
                .iter()
                .zip(segment.first_line..)
                .any(|(level, line)| filter.accepts_without_text(line, *level));
            if !wanted {
                continue;
            }
            let data = self.segment_bytes(position, 0, u64::MAX)?;
            let segment = &self.segments[position];
            filter.collect(segment.first_line, &segment.levels, &data, segment.gz.is_some(), 0, &mut matches);
        }
        self.matches = matches;
        self.base_row = 0;
        Ok(())
    }

    fn gz_bytes(&mut self, index: u32, fingerprint: Fingerprint) -> io::Result<Arc<Vec<u8>>> {
        let path = self.gz_path(index);
        if let Some((cached_path, cached_fingerprint, data)) = &self.cache {
            if *cached_path == path && *cached_fingerprint == fingerprint {
                return Ok(data.clone());
            }
        }
        let mut data = Vec::new();
        GzDecoder::new(File::open(&path)?).read_to_end(&mut data)?;
        let data = Arc::new(data);
        self.cache = Some((path, fingerprint, data.clone()));
        Ok(data)
    }

    fn segment_bytes(&mut self, position: usize, from: u64, to: u64) -> io::Result<Vec<u8>> {
        let segment = &self.segments[position];
        let to = to.min(segment.bytes);
        match segment.gz {
            Some((index, fingerprint)) => {
                let data = self.gz_bytes(index, fingerprint)?;
                Ok(data[from as usize..to as usize].to_vec())
            }
            None => read_range(&self.path, from, to - from),
        }
    }

    fn fetch(&mut self, begin: u64, end: u64) -> io::Result<Vec<LogViewRow>> {
        if begin >= end {
            return Ok(Vec::new());
        }
        let wanted: Vec<u64> =
            self.matches[(begin - self.base_row) as usize..(end - self.base_row) as usize].to_vec();
        let mut rows = Vec::with_capacity(wanted.len());
        let mut next = 0;
        while next < wanted.len() {
            let position = self.segments.partition_point(|s| s.end_line() <= wanted[next]);
            let segment = &self.segments[position];
            let group_end = next + wanted[next..].partition_point(|line| *line < segment.end_line());
            let local_first = (wanted[next] - segment.first_line) as usize;
            let local_last = (wanted[group_end - 1] - segment.first_line) as usize;
            let checkpoint = local_first / CHECKPOINT_STRIDE;
            let from = segment.checkpoints[checkpoint];
            let to = segment
                .checkpoints
                .get(local_last / CHECKPOINT_STRIDE + 1)
                .copied()
                .unwrap_or(u64::MAX);
            let (first_line, complete) = (segment.first_line, segment.gz.is_some());
            let before = rows.len();
            let data = self.segment_bytes(position, from, to)?;
            let segment = &self.segments[position];
            let mut line = first_line + (checkpoint * CHECKPOINT_STRIDE) as u64;
            let mut target = next;
            for_each_line(&data, complete, |_, text| {
                if target < group_end && wanted[target] == line {
                    rows.push(LogViewRow {
                        row: begin + target as u64,
                        level: LEVEL_NAMES[segment.levels[(line - first_line) as usize] as usize]
                            .to_string(),
                        text: mask_sensitive_data(&String::from_utf8_lossy(text)),
                    });
                    target += 1;
                }
                line += 1;
            });
            if rows.len() - before != group_end - next {
                return Err(io::Error::new(io::ErrorKind::InvalidData, "log segment changed while reading"));
            }
            next = group_end;
        }
        Ok(rows)
    }
}

fn read_range(path: &Path, from: u64, len: u64) -> io::Result<Vec<u8>> {
    let mut file = File::open(path)?;
    file.seek(SeekFrom::Start(from))?;
    let mut data = Vec::new();
    file.take(len).read_to_end(&mut data)?;
    Ok(data)
}

fn index_lines(segment: &mut Segment, data: &[u8], complete: bool) {
    let base = segment.bytes;
    let consumed = for_each_line(data, complete, |offset, text| {
        let count = segment.levels.len();
        if count.is_multiple_of(CHECKPOINT_STRIDE) {
            segment.checkpoints.push(base + offset as u64);
        }
        let level = parse_level(text).unwrap_or(segment.end_level);
        segment.levels.push(level);
        segment.end_level = level;
    });
    segment.hash = fnv(segment.hash, &data[..consumed]);
    segment.bytes = base + consumed as u64;
}

fn for_each_line(data: &[u8], complete: bool, mut f: impl FnMut(usize, &[u8])) -> usize {
    let mut start = 0;
    while start < data.len() {
        let end = match data[start..].iter().position(|&b| b == b'\n') {
            Some(newline) => start + newline,
            None if complete => data.len(),
            None => break,
        };
        let mut text = &data[start..end];
        if let [rest @ .., b'\r'] = text {
            text = rest;
        }
        if !is_blank(text) {
            f(start, text);
        }
        start = (end + 1).min(data.len());
    }
    start
}

fn is_js_whitespace(c: char) -> bool {
    matches!(
        c,
        '\t' | '\n' | '\u{0B}' | '\u{0C}' | '\r' | ' ' | '\u{A0}' | '\u{1680}' | '\u{2000}'..='\u{200A}'
            | '\u{2028}' | '\u{2029}' | '\u{202F}' | '\u{205F}' | '\u{3000}' | '\u{FEFF}'
    )
}

fn is_blank(text: &[u8]) -> bool {
    if text.is_ascii() {
        return text.iter().all(|&b| is_js_whitespace(b as char));
    }
    String::from_utf8_lossy(text).chars().all(is_js_whitespace)
}

const JS_WS: &str = r"[\t\n\x0B\x0C\r \x{A0}\x{1680}\x{2000}-\x{200A}\x{2028}\x{2029}\x{202F}\x{205F}\x{3000}\x{FEFF}]";
const JS_DOT: &str = r"[^\n\r\x{2028}\x{2029}]";

static LINE_PATTERNS: Lazy<[Regex; 3]> = Lazy::new(|| {
    let build = |pattern: &str| {
        Regex::new(&pattern.replace("WS", JS_WS).replace("DOT", JS_DOT)).expect("log line pattern")
    };
    [
        build(r"^WS*\[(\d{2}:\d{2}:\d{2})\]WS+\[([^/]+)/([^\]]+)\]:WS*(DOT*)$"),
        build(r"^WS*\[([^\]]+)\]WS+\[([^/]+)/([^\]]+)\]WS+\[[^\]]+\]:WS*(DOT*)$"),
        build(r"^WS*\[([^\]]+)\]WS+\[([^/]+)/([^\]]+)\]:WS*(DOT*)$"),
    ]
});

fn parse_level(text: &[u8]) -> Option<u8> {
    let first = text.iter().position(|&b| !matches!(b, b' ' | b'\t' | b'\x0B' | b'\x0C'))?;
    if text[first] != b'[' && text[first].is_ascii() {
        return None;
    }
    let line = String::from_utf8_lossy(text);
    if !line.trim_start_matches(is_js_whitespace).starts_with('[') {
        return None;
    }
    let level = LINE_PATTERNS
        .iter()
        .find_map(|pattern| pattern.captures(&line))?
        .get(3)?
        .as_str()
        .to_uppercase();
    Some(
        LEVEL_NAMES[..5]
            .iter()
            .position(|name| *name == level)
            .map_or(UNKNOWN, |index| index as u8),
    )
}

const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;

fn fnv(mut hash: u64, data: &[u8]) -> u64 {
    for &byte in data {
        hash ^= byte as u64;
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    hash
}
