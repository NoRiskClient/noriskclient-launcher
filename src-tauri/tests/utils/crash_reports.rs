use noriskclient_launcher_v3_lib::utils::crash_reports::{launch_marker, report_of_game};
use noriskclient_launcher_v3_lib::utils::log_archive::GameSession;
use std::path::{Path, PathBuf};
use uuid::Uuid;

fn pick(reports: &[PathBuf], log: &Path, minecraft_version: Option<&str>) -> Option<PathBuf> {
    let session = GameSession {
        minecraft_version: minecraft_version.map(str::to_string),
        log: log.to_path_buf(),
    };
    report_of_game(reports, Uuid::new_v4(), Some(&session))
}

struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("nrc-crash-reports-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    fn write(&self, name: &str, text: &str) -> PathBuf {
        let path = self.0.join(name);
        std::fs::write(&path, text).unwrap();
        path
    }

    fn report(&self, name: &str, version: &str) -> PathBuf {
        self.write(
            name,
            &format!("---- Minecraft Crash Report ----\n-- System Details --\nDetails:\n\tMinecraft Version: {version}\n"),
        )
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn a_report_of_another_minecraft_version_is_left_out() {
    let folder = Folder::new("other-version");
    let foreign = folder.report("crash-2.txt", "26.3");
    let own = folder.report("crash-1.txt", "26.1.2");
    let log = folder.write("game.log", "Stopping!\n");

    assert_eq!(pick(&[foreign.clone()], &log, Some("26.1.2")), None);
    assert_eq!(pick(&[foreign, own.clone()], &log, Some("26.1.2")), Some(own));
}

#[test]
fn the_report_named_in_the_log_wins_over_a_newer_one() {
    let folder = Folder::new("named");
    let foreign = folder.report("crash-2.txt", "26.3");
    let own = folder.report("crash-1.txt", "26.3");
    let log = folder.write("game.log", "Crash report saved to: #@!@# /games/crash-reports/crash-1.txt\n");

    assert_eq!(pick(&[foreign, own.clone()], &log, Some("26.3")), Some(own));
}

#[test]
fn the_newest_report_stays_when_nothing_speaks_against_it() {
    let folder = Folder::new("newest");
    let without_version = folder.write("crash-3.txt", "---- Minecraft Crash Report ----\n");
    let older = folder.report("crash-1.txt", "26.3");
    let missing_log = folder.0.join("missing.log");
    let reports = [without_version.clone(), older];

    assert_eq!(pick(&reports, &missing_log, Some("26.3")), Some(without_version.clone()));
    assert_eq!(pick(&reports, &missing_log, None), Some(without_version));
}

#[test]
fn a_pre_release_is_known_by_its_id() {
    let folder = Folder::new("pre-release");
    let report = folder.write(
        "crash-1.txt",
        "\tMinecraft Version: 1.21 Pre-Release 1\n\tMinecraft Version ID: 1.21-pre1\n",
    );
    let log = folder.0.join("missing.log");

    assert_eq!(pick(&[report.clone()], &log, Some("1.21-pre1")), Some(report));
}

#[test]
fn the_report_with_the_id_of_the_launch_is_taken() {
    let folder = Folder::new("launch-id");
    let marked = |name: &str, id| {
        let text = format!("\tMinecraft Version: 26.3\n\tJVM Flags: 2 total; -Xmx4096M {}\n", launch_marker(id));
        folder.write(name, &text)
    };
    let (own_id, other_id) = (Uuid::new_v4(), Uuid::new_v4());
    let own = marked("crash-1.txt", own_id);
    let other = marked("crash-2.txt", other_id);
    let unmarked = folder.report("crash-3.txt", "26.3");
    let reports = [unmarked.clone(), other.clone(), own.clone()];

    assert_eq!(report_of_game(&reports, own_id, None), Some(own));
    assert_eq!(report_of_game(&[other.clone()], own_id, None), None);
    assert_eq!(report_of_game(&[other, unmarked.clone()], own_id, None), Some(unmarked));
}
