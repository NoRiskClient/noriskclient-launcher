use std::path::{Path, PathBuf};

use noriskclient_launcher_v3_lib::utils::bounded_log_writer::BoundedLogWriter;
use noriskclient_launcher_v3_lib::utils::log_view::*;

const ALL: [&str; 6] = ["ERROR", "WARN", "INFO", "DEBUG", "TRACE", "UNKNOWN"];

fn filter(levels: &[&str], search: &str) -> LogViewFilter {
    LogViewFilter {
        levels: levels.iter().map(|l| l.to_string()).collect(),
        search: search.to_string(),
        from_line: 0,
    }
}

fn everything() -> LogViewFilter {
    filter(&ALL, "")
}

fn info(n: usize) -> String {
    format!("[12:00:00] [main/INFO]: line {n:04}\n")
}

fn texts(path: &Path, f: &LogViewFilter) -> Vec<(u64, String)> {
    log_view_rows(path, f, 0, MAX_ROWS_PER_REQUEST)
        .unwrap()
        .rows
        .into_iter()
        .map(|r| (r.row, r.text))
        .collect()
}

static ONE_AT_A_TIME: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

struct Session {
    _guard: tokio::sync::MutexGuard<'static, ()>,
    _dir: tempfile::TempDir,
    path: PathBuf,
    writer: BoundedLogWriter,
}

impl Session {
    async fn new(limit: u64) -> Self {
        let guard = ONE_AT_A_TIME.lock().await;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("nrc-process.log");
        let writer = BoundedLogWriter::create_with_limit(path.clone(), limit).await.unwrap();
        Self { _guard: guard, _dir: dir, path, writer }
    }

    async fn write(&mut self, text: &str) {
        self.writer.write_all(text.as_bytes()).await.unwrap();
    }

    async fn lines(&mut self, range: std::ops::Range<usize>) {
        for n in range {
            self.write(&info(n)).await;
        }
    }
}

#[tokio::test]
async fn rows_keep_their_numbers_while_lines_are_appended() {
    let mut s = Session::new(1 << 20).await;
    s.lines(0..3).await;
    s.write("[12:00:00] [main/INFO]: half").await;
    let before = texts(&s.path, &everything());
    assert_eq!(before.len(), 3);

    s.write(" done\n").await;
    s.lines(3..5).await;
    let after = texts(&s.path, &everything());
    assert_eq!(&after[..3], &before[..]);
    assert_eq!(after[3], (3, "[12:00:00] [main/INFO]: half done".to_string()));
    assert_eq!(after.len(), 6);
    let status = log_view_status(&s.path, &everything()).unwrap();
    assert_eq!((status.first, status.total, status.lines), (0, 6, 6));
}

#[tokio::test]
async fn blank_lines_are_not_rows_and_line_endings_are_stripped() {
    let mut s = Session::new(1 << 20).await;
    s.write("first\r\n\n   \r\nsecond\n").await;
    let rows = texts(&s.path, &everything());
    assert_eq!(rows, vec![(0, "first".to_string()), (1, "second".to_string())]);
}

#[tokio::test]
async fn continuation_lines_inherit_the_level_of_the_line_above() {
    let mut s = Session::new(1 << 20).await;
    s.write("plain start\n[12:00:00] [main/ERROR]: boom\n\tat Foo.bar\n[x] [main/FATAL]: odd\n[2024-01-01 12:00:00] [main/WARN] [mod/]: neo\ntail\n")
        .await;
    let levels: Vec<String> = log_view_rows(&s.path, &everything(), 0, 100)
        .unwrap()
        .rows
        .into_iter()
        .map(|r| r.level)
        .collect();
    assert_eq!(levels, ["INFO", "ERROR", "ERROR", "UNKNOWN", "WARN", "WARN"]);
}

#[tokio::test]
async fn level_filter_and_search_number_only_the_matching_lines() {
    let mut s = Session::new(1 << 20).await;
    s.write("[12:00:00] [main/INFO]: Loading mods\n[12:00:00] [main/ERROR]: Mixin failed\n\tat Mixin.apply\n[12:00:00] [main/INFO]: loading world\n")
        .await;
    let all = log_view_status(&s.path, &everything()).unwrap();

    let errors = filter(&["ERROR"], "");
    let rows = texts(&s.path, &errors);
    assert_eq!(rows, vec![(0, "[12:00:00] [main/ERROR]: Mixin failed".to_string()), (1, "\tat Mixin.apply".to_string())]);
    let status = log_view_status(&s.path, &errors).unwrap();
    assert_ne!(status.generation, all.generation);
    assert_eq!((status.total, status.lines), (2, 4));

    let search = filter(&ALL, "LOADING");
    let rows = texts(&s.path, &search);
    assert_eq!(rows.iter().map(|r| r.0).collect::<Vec<_>>(), [0, 1]);
    assert!(rows[1].1.ends_with("loading world"));

    let hidden = filter(&["DEBUG"], "");
    let status = log_view_status(&s.path, &hidden).unwrap();
    assert_eq!((status.total, status.lines), (0, 4));
}

#[tokio::test]
async fn the_same_filter_keeps_its_generation_while_lines_arrive() {
    let mut s = Session::new(1 << 20).await;
    s.lines(0..2).await;
    let first = log_view_status(&s.path, &everything()).unwrap();
    s.lines(2..4).await;
    let second = log_view_status(&s.path, &everything()).unwrap();
    assert_eq!(first.generation, second.generation);
    assert_eq!(second.total, 4);
}

#[tokio::test]
async fn rotations_while_polled_keep_numbering_and_text() {
    let mut s = Session::new(600).await;
    let f = everything();
    let mut seen: Vec<(u64, String)> = Vec::new();
    let mut generation = None;
    for batch in 0..40 {
        s.lines(batch * 5..batch * 5 + 5).await;
        let status = log_view_status(&s.path, &f).unwrap();
        assert_eq!(*generation.get_or_insert(status.generation), status.generation);
        let rows = log_view_rows(&s.path, &f, status.first, MAX_ROWS_PER_REQUEST).unwrap().rows;
        for row in &rows {
            if let Some((_, text)) = seen.iter().find(|(r, _)| *r == row.row) {
                assert_eq!(text, &row.text);
            }
        }
        for row in rows {
            if !seen.iter().any(|(r, _)| *r == row.row) {
                seen.push((row.row, row.text));
            }
        }
    }
    let status = log_view_status(&s.path, &f).unwrap();
    assert!(status.first > 0);
    assert!(s.path.with_file_name("nrc-process.log.5.gz").exists());
    let line_texts: Vec<&String> = seen.iter().filter(|(_, t)| t.starts_with("[12")).map(|(_, t)| t).collect();
    let expected: Vec<String> = (0..200).map(|n| info(n).trim_end().to_string()).collect();
    assert_eq!(line_texts, expected.iter().collect::<Vec<_>>());
    assert!(seen.windows(2).all(|w| w[1].0 == w[0].0 + 1));
}

#[tokio::test]
async fn several_rotations_between_polls_keep_numbering() {
    let mut s = Session::new(600).await;
    let f = everything();
    s.lines(0..3).await;
    let before = log_view_rows(&s.path, &f, 0, 100).unwrap();
    s.lines(3..60).await;
    assert!(s.path.with_file_name("nrc-process.log.3.gz").exists());
    let after = log_view_rows(&s.path, &f, 0, MAX_ROWS_PER_REQUEST).unwrap();
    assert_eq!(after.status.generation, before.status.generation);
    assert_eq!(&after.rows[..3], &before.rows[..]);
    assert!(after.rows.last().unwrap().text.ends_with("line 0059"));
}

#[tokio::test]
async fn first_advances_when_the_oldest_segment_is_deleted() {
    let mut s = Session::new(600).await;
    let f = everything();
    let mut last_first = 0;
    let mut advanced = false;
    for n in 0..200 {
        s.lines(n..n + 1).await;
        let status = log_view_status(&s.path, &f).unwrap();
        assert!(status.first >= last_first);
        advanced |= status.first > last_first;
        last_first = status.first;
        let rows = log_view_rows(&s.path, &f, status.total - 1, 1).unwrap().rows;
        assert_eq!(rows[0].text, info(n).trim_end());
    }
    assert!(advanced);
}

#[tokio::test]
async fn masked_text_is_returned_and_cannot_be_found() {
    let mut s = Session::new(1 << 20).await;
    s.write("[12:00:00] [main/INFO]: args --accessToken supersecret99\n[12:00:00] [main/INFO]: other\n").await;
    let rows = texts(&s.path, &everything());
    assert!(!rows[0].1.contains("supersecret99"));
    assert!(rows[0].1.contains("--accessToken *****"));
    assert_eq!(log_view_status(&s.path, &filter(&ALL, "supersecret")).unwrap().total, 0);
    assert_eq!(log_view_status(&s.path, &filter(&ALL, "token *****")).unwrap().total, 1);
}

#[tokio::test]
async fn copied_text_keeps_the_newest_rows_when_capped() {
    let mut s = Session::new(1 << 20).await;
    s.lines(0..10).await;
    let f = everything();
    let line = info(0).trim_end().len() as u64;
    let full = log_view_text(&s.path, &f, 0, 9, u64::MAX).unwrap();
    assert_eq!(full.lines().count(), 10);
    let capped = log_view_text(&s.path, &f, 0, 9, line * 3 + 2).unwrap();
    assert_eq!(capped, (7..10).map(|n| info(n).trim_end().to_string()).collect::<Vec<_>>().join("\n"));
    let partial = log_view_text(&s.path, &f, 2, 3, u64::MAX).unwrap();
    assert!(partial.ends_with("line 0003") && partial.starts_with(info(2).trim_end()));
}

#[tokio::test]
async fn clearing_hides_lines_before_the_line_end_at_click_time() {
    let mut s = Session::new(600).await;
    for n in (0..120).step_by(5) {
        s.lines(n..n + 5).await;
        log_view_status(&s.path, &everything()).unwrap();
    }
    let status = log_view_status(&s.path, &everything()).unwrap();
    assert!(status.line_end > status.lines);
    let cleared = LogViewFilter { from_line: status.line_end, ..everything() };
    let after_clear = log_view_status(&s.path, &cleared).unwrap();
    assert_ne!(after_clear.generation, status.generation);
    assert_eq!(after_clear.total, 0);
    s.lines(120..122).await;
    let rows = texts(&s.path, &cleared);
    assert_eq!(rows.len(), 2);
    assert!(rows[1].1.ends_with("line 0121"));
}

#[tokio::test]
async fn a_missing_log_is_an_empty_view() {
    let dir = tempfile::tempdir().unwrap();
    let status = log_view_status(&dir.path().join("nrc-process.log"), &everything()).unwrap();
    assert_eq!((status.first, status.total, status.lines, status.line_end), (0, 0, 0, 0));
}

async fn rotations_between_polls_keep_numbering(lines_per_step: usize) {
    let mut s = Session::new(600).await;
    let f = everything();
    s.lines(0..3).await;
    let start = log_view_status(&s.path, &f).unwrap();
    let mut written = 3;
    for _ in 0..12 {
        s.lines(written..written + lines_per_step).await;
        written += lines_per_step;
        let status = log_view_status(&s.path, &f).unwrap();
        assert_eq!(status.generation, start.generation);
        let last = log_view_rows(&s.path, &f, status.total - 1, 1).unwrap().rows;
        assert_eq!(last[0].text, info(written - 1).trim_end());
    }
    let status = log_view_status(&s.path, &f).unwrap();
    assert!(status.first > 0);
    assert!(status.line_end > status.lines);
}

#[tokio::test]
async fn two_rotations_between_polls_keep_numbering() {
    rotations_between_polls_keep_numbering(28).await;
}

#[tokio::test]
async fn rotations_that_also_delete_the_oldest_segment_keep_numbering() {
    rotations_between_polls_keep_numbering(45).await;
}

const MARKER: &str = "[NRC] log rotated -- previous chunk gzipped to nrc-process.log.N.gz; cap is 10 MB per segment, 5 backups.\n";

fn gz(path: &Path, index: u32) -> PathBuf {
    path.with_file_name(format!("nrc-process.log.{index}.gz"))
}

fn rotate_polling_each_step(path: &Path, poll: &mut dyn FnMut()) {
    use std::io::Write;
    let _ = std::fs::remove_file(gz(path, 5));
    poll();
    for index in (1..=4).rev() {
        if gz(path, index).exists() {
            std::fs::rename(gz(path, index), gz(path, index + 1)).unwrap();
            poll();
        }
    }
    let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    encoder.write_all(&std::fs::read(path).unwrap()).unwrap();
    let compressed = encoder.finish().unwrap();
    std::fs::write(gz(path, 1), &compressed[..compressed.len() / 2]).unwrap();
    poll();
    std::fs::write(gz(path, 1), &compressed).unwrap();
    poll();
    std::fs::write(path, &MARKER[..10]).unwrap();
    poll();
    std::fs::write(path, MARKER).unwrap();
}

#[tokio::test]
async fn polls_during_each_step_of_a_rotation_keep_numbering() {
    let _guard = ONE_AT_A_TIME.lock().await;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("nrc-process.log");
    let f = everything();
    let append = |from: usize, to: usize| {
        use std::io::Write;
        let mut file = std::fs::OpenOptions::new().create(true).append(true).open(&path).unwrap();
        for n in from..to {
            file.write_all(info(n).as_bytes()).unwrap();
        }
    };
    append(0, 10);
    let generation = log_view_status(&path, &f).unwrap().generation;
    let mut poll = || {
        if let Ok(status) = log_view_status(&path, &f) {
            assert_eq!(status.generation, generation);
        }
    };
    for step in 1..=8 {
        rotate_polling_each_step(&path, &mut poll);
        append(step * 10, step * 10 + 5);
        if step % 2 == 0 {
            rotate_polling_each_step(&path, &mut || {});
        }
        append(step * 10 + 5, step * 10 + 10);
        poll();
    }
    let status = log_view_status(&path, &f).unwrap();
    assert_eq!(status.generation, generation);
    assert!(status.first > 0);
    let last = log_view_rows(&path, &f, status.total - 1, 1).unwrap().rows;
    assert_eq!(last[0].text, info(89).trim_end());
}

#[tokio::test]
async fn segments_with_equal_size_and_time_keep_numbering() {
    use std::io::Write;
    let _guard = ONE_AT_A_TIME.lock().await;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("nrc-process.log");
    let f = everything();
    let same_time = std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_700_000_000);
    let chunk = |step: usize| (step * 10..step * 10 + 10).map(info).collect::<String>();
    std::fs::write(&path, chunk(0)).unwrap();
    let generation = log_view_status(&path, &f).unwrap().generation;

    for step in 1..=8 {
        for index in (1..=4).rev().filter(|index| gz(&path, *index).exists()) {
            std::fs::rename(gz(&path, index), gz(&path, index + 1)).unwrap();
        }
        let file = std::fs::File::create(gz(&path, 1)).unwrap();
        let mut encoder = flate2::write::GzEncoder::new(file, flate2::Compression::none());
        encoder.write_all(&std::fs::read(&path).unwrap()).unwrap();
        encoder.finish().unwrap().set_modified(same_time).unwrap();
        std::fs::write(&path, chunk(step)).unwrap();

        let status = log_view_status(&path, &f).unwrap();
        assert_eq!(status.generation, generation);
        assert_eq!(status.line_end, (step as u64 + 1) * 10);
        let last = log_view_rows(&path, &f, status.total - 1, 1).unwrap().rows;
        assert_eq!(last[0].text, info(step * 10 + 9).trim_end());
    }
}
