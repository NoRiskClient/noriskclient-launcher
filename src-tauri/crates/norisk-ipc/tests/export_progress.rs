use std::path::PathBuf;

use norisk_ipc::ExportProgress;

fn at(done: u32, total: u32) -> ExportProgress {
    ExportProgress {
        source: PathBuf::from("clip.mp4"),
        destination: None,
        done,
        total,
    }
}

#[test]
fn progress_runs_from_nothing_to_one_and_an_empty_clip_counts_as_done() {
    assert_eq!(at(0, 900).fraction(), 0.0);
    assert_eq!(at(450, 900).fraction(), 0.5);
    assert_eq!(at(900, 900).fraction(), 1.0);
    assert_eq!(at(1000, 900).fraction(), 1.0);
    assert_eq!(at(0, 0).fraction(), 1.0);
}
