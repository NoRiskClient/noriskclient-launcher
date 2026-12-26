use noriskclient_launcher_v3_lib::utils::clip_library::*;
use noriskclient_launcher_v3_lib::utils::clip_markers::{ClipMarker, MarkerKind};
use noriskclient_launcher_v3_lib::utils::file_names::plain;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

fn write_clip(dir: &Path, name: &str, bytes: usize) -> PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, vec![0u8; bytes]).unwrap();
    path
}

#[test]
fn a_gif_sits_next_to_its_clip_under_the_same_name() {
    let dir = temp_dir("gif-destination");
    let clip = write_clip(&dir, "fight.mp4", 10);

    let gif = gif_destination(&dir, &clip).unwrap();
    assert_eq!(gif.file_name().unwrap(), "fight.gif");
}

#[test]
fn a_second_gif_of_the_same_clip_gets_a_number() {
    let dir = temp_dir("gif-collision");
    let clip = write_clip(&dir, "fight.mp4", 10);
    write_clip(&dir, "fight.gif", 10);

    let gif = gif_destination(&dir, &clip).unwrap();
    assert_eq!(gif.file_name().unwrap(), "fight2.gif");
}

#[test]
fn exports_keep_their_own_suffixes_apart() {
    let dir = temp_dir("gif-suffixes");
    let clip = write_clip(&dir, "fight.mp4", 10);

    assert_eq!(
        shaped_destination(&dir, &clip, norisk_ipc::ClipShape::Vertical)
            .unwrap()
            .file_name()
            .unwrap(),
        "fight_vertical.mp4"
    );
    assert_eq!(
        trimmed_destination(&dir, &clip).unwrap().file_name().unwrap(),
        "fight_trimmed.mp4"
    );
}

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("nrc-clip-test-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn details_with(tracks: Vec<ClipAudioTrack>) -> ClipDetails {
    ClipDetails {
        duration_seconds: 10.0,
        width: 1920,
        height: 1080,
        fps: 60,
        peak_step_ms: 20,
        audio_tracks: tracks,
        game: None,
        server: None,
        favourite: false,
        markers: Vec::new(),
    }
}

fn track(label: &str, adjustable: bool, peaks: Vec<u8>) -> ClipAudioTrack {
    ClipAudioTrack {
        label: label.to_string(),
        stream: 0,
        adjustable,
        peaks,
    }
}

#[test]
fn a_clip_with_no_sidecar_simply_has_none() {
    let dir = temp_dir("no-sidecar");
    let clip = write_clip(&dir, "a.mp4", 10);
    assert!(read_details(&clip).is_none());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn details_survive_a_round_trip() {
    let dir = temp_dir("sidecar-round-trip");
    let clip = write_clip(&dir, "a.mp4", 10);

    let details = details_with(vec![
        track("Mix", false, vec![10, 20, 30]),
        track("Microphone", true, vec![0, 200, 0]),
    ]);
    write_details(&clip, &details).unwrap();

    let read = read_details(&clip).expect("the sidecar was just written");
    assert_eq!(read.audio_tracks.len(), 2);
    assert_eq!(read.audio_tracks[1].label, "Microphone");
    assert_eq!(read.audio_tracks[1].peaks, vec![0, 200, 0]);
    assert!(read.audio_tracks[1].adjustable);

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_damaged_sidecar_is_ignored_rather_than_fatal() {
    let dir = temp_dir("sidecar-damaged");
    let clip = write_clip(&dir, "a.mp4", 10);
    std::fs::create_dir_all(meta_dir()).unwrap();
    std::fs::write(details_path(&clip), b"{ this is not json").unwrap();

    assert!(
        read_details(&clip).is_none(),
        "a clip must still open when only its description is broken"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn deleting_a_clip_takes_its_sidecar_with_it() {
    let dir = temp_dir("sidecar-delete");
    let clip = write_clip(&dir, "a.mp4", 10);
    write_details(&clip, &details_with(Vec::new())).unwrap();
    let sidecar = details_path(&clip);
    assert!(sidecar.exists());

    delete(&dir, &clip).unwrap();

    assert!(
        !sidecar.exists(),
        "a stray sidecar would later be handed to whatever clip took the same name"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn slicing_a_clip_that_only_ever_had_a_mix_keeps_it() {
    let details = details_with(vec![track("Mix", false, vec![10, 20, 30, 40])]);
    let cut = details.sliced(0.0, 0.08);
    assert_eq!(cut.audio_tracks[0].peaks, vec![10, 20, 30, 40]);
}

#[test]
fn slicing_past_the_end_does_not_panic() {
    let details = details_with(vec![track("Mix", false, vec![1, 2, 3])]);
    assert!(details.sliced(90.0, 120.0).audio_tracks.is_empty());
    assert_eq!(details.sliced(0.0, 900.0).audio_tracks[0].peaks.len(), 3);
}

#[test]
fn slicing_a_silent_clip_gives_no_lanes() {
    assert!(details_with(Vec::new()).sliced(0.0, 5.0).audio_tracks.is_empty());
}

#[test]
fn a_path_outside_the_clip_folder_is_refused() {
    let dir = temp_dir("guard-inside");
    let outside = std::env::temp_dir().join("nrc-guard-inside-outside.mp4");
    std::fs::write(&outside, b"x").unwrap();

    assert!(guard_inside(&dir, &outside).is_err());

    let inside = write_clip(&dir, "a.mp4", 10);
    assert!(guard_inside(&dir, &inside).is_ok());

    let _ = std::fs::remove_file(&outside);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_file_that_is_not_a_clip_is_refused() {
    let dir = temp_dir("guard-extension");
    let text = write_clip(&dir, "notes.txt", 10);
    assert!(guard_inside(&dir, &text).is_err());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_missing_folder_is_empty_rather_than_an_error() {
    let dir = std::env::temp_dir().join("nrc-clip-test-does-not-exist");
    let _ = std::fs::remove_dir_all(&dir);
    assert!(list(&dir).unwrap().is_empty());
}

#[test]
fn only_mp4_files_are_listed() {
    let dir = temp_dir("filter");
    write_clip(&dir, "a.mp4", 10);
    write_clip(&dir, "notes.txt", 10);
    write_clip(&dir, "b.MP4", 10);

    let names: Vec<_> = list(&dir).unwrap().into_iter().map(|c| c.name).collect();
    assert_eq!(names.len(), 2, "got {names:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_trimmed_clip_keeps_its_server_and_old_sidecars_still_load() {
    let recorded = ClipDetails {
        server: Some("hypixel.net".into()),
        game: Some("Minecraft".into()),
        ..details_with(Vec::new())
    };
    assert_eq!(recorded.sliced(1.0, 4.0).server.as_deref(), Some("hypixel.net"));

    let old: ClipDetails = serde_json::from_str(
        r#"{"durationSeconds":5.0,"width":1920,"height":1080,"fps":60,"peakStepMs":20,"audioTracks":[],"game":"Minecraft"}"#,
    )
    .unwrap();
    assert_eq!(old.server, None);
}

fn entry(name: &str, size_bytes: u64, created_at: i64, favourite: bool) -> ClipEntry {
    ClipEntry {
        path: format!("{name}.mp4").into(),
        name: name.into(),
        size_bytes,
        created_at,
        duration_seconds: None,
        game: None,
        server: None,
        thumbnail: None,
        favourite,
        managed: true,
    }
}

fn someone_elses(name: &str, size_bytes: u64, created_at: i64) -> ClipEntry {
    ClipEntry {
        managed: false,
        ..entry(name, size_bytes, created_at, false)
    }
}

fn library() -> Vec<ClipEntry> {
    vec![
        entry("new", 40, 300, false),
        entry("mid", 40, 200, false),
        entry("old", 40, 100, false),
    ]
}

#[test]
fn a_video_the_launcher_did_not_write_is_never_deleted() {
    let clips = vec![
        entry("clip", 40, 300, false),
        someone_elses("holiday-2019", 40, 200),
        someone_elses("wedding", 40, 100),
    ];

    let plan = cleanup_plan(&clips, 40, &[]);

    assert_eq!(
        plan.remove,
        vec![PathBuf::from("clip.mp4")],
        "only our own clip may go, however far over the limit we are",
    );
    assert_eq!(plan.spared, 2);
    assert!(plan.over_by > 0, "the folder stays over the limit, and that is correct");
}

#[test]
fn cleanup_takes_the_oldest_until_it_fits() {
    let plan = cleanup_plan(&library(), 100, &[]);

    assert_eq!(
        plan.remove,
        vec![PathBuf::from("old.mp4")],
        "the oldest goes first, and only as many as needed",
    );
    assert_eq!(plan.over_by, 0);
    assert_eq!(plan.spared, 0);
}

#[test]
fn cleanup_keeps_going_until_it_actually_fits() {
    let plan = cleanup_plan(&library(), 45, &[]);
    assert_eq!(
        plan.remove,
        vec![PathBuf::from("old.mp4"), PathBuf::from("mid.mp4")],
    );
    assert_eq!(plan.over_by, 0);
}

#[test]
fn cleanup_keeps_the_new_clip_however_its_folder_is_written() {
    let clips = library();

    let plan = cleanup_plan(&clips, 0, &[Path::new("elsewhere").join("clips").join("NEW.mp4")]);

    assert!(!plan.remove.contains(&clips[0].path), "the clip that was just saved was deleted");
}

#[test]
fn gifs_show_in_the_usage_but_never_cost_a_clip() {
    let dir = temp_dir("gif-usage");
    write_clip(&dir, "fight.mp4", 10);
    write_clip(&dir, "fight.gif", 5);

    assert_eq!(usage(&dir, 1).unwrap().used_bytes, 15);
    assert_eq!(cleanup_plan(&list(&dir).unwrap(), 10, &[]), Cleanup::default());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn cleanup_does_nothing_when_there_is_room() {
    assert_eq!(cleanup_plan(&library(), 1000, &[]), Cleanup::default());
}

#[test]
fn cleanup_steps_over_a_marked_clip_and_takes_the_next() {
    let mut clips = library();
    clips[2].favourite = true;

    let plan = cleanup_plan(&clips, 100, &[]);

    assert_eq!(
        plan.remove,
        vec![PathBuf::from("mid.mp4")],
        "the marked clip must be passed over, not deleted",
    );
    assert_eq!(plan.spared, 1);
    assert_eq!(plan.over_by, 0);
}

#[test]
fn cleanup_would_rather_stay_over_the_limit_than_take_a_marked_clip() {
    let clips: Vec<ClipEntry> = library()
        .into_iter()
        .map(|mut clip| {
            clip.favourite = true;
            clip
        })
        .collect();

    let plan = cleanup_plan(&clips, 40, &[]);

    assert!(plan.remove.is_empty(), "nothing marked may be deleted");
    assert_eq!(plan.spared, 3);
    assert_eq!(plan.over_by, 80, "and the caller is told how far over it is");
}

fn jpeg() -> Vec<u8> {
    let mut bytes = vec![0xFF, 0xD8];
    bytes.extend_from_slice(&[0u8; 64]);
    bytes
}

#[test]
fn a_still_is_written_beside_its_clip() {
    let dir = temp_dir("thumb");
    let clip = write_clip(&dir, "thumb-written.mp4", 32);

    let written = write_thumbnail(&dir, &clip, &jpeg()).unwrap();

    assert!(written.exists());
    assert_eq!(list(&dir).unwrap()[0].thumbnail, Some(written));
}

#[test]
fn a_clip_without_a_still_reports_none() {
    let dir = temp_dir("thumb-none");
    write_clip(&dir, "thumb-absent.mp4", 32);

    assert_eq!(list(&dir).unwrap()[0].thumbnail, None);
}

#[test]
fn something_that_is_not_a_jpeg_is_refused() {
    let dir = temp_dir("thumb-bogus");
    let clip = write_clip(&dir, "thumb-bogus.mp4", 32);

    assert!(write_thumbnail(&dir, &clip, b"<html>nope</html>").is_err());
    assert!(!thumbnail_path(&clip).exists());
}

#[test]
fn an_enormous_still_is_refused() {
    let dir = temp_dir("thumb-huge");
    let clip = write_clip(&dir, "thumb-huge.mp4", 32);

    let mut huge = jpeg();
    huge.resize(MAX_THUMBNAIL_BYTES + 1, 0);
    assert!(write_thumbnail(&dir, &clip, &huge).is_err());
}

#[test]
fn a_still_cannot_be_written_outside_the_clip_folder() {
    let dir = temp_dir("thumb-escape");
    let outside = temp_dir("thumb-escape-target");
    let stranger = write_clip(&outside, "stranger.mp4", 16);

    assert!(write_thumbnail(&dir, &stranger, &jpeg()).is_err());
}

#[test]
fn deleting_a_clip_takes_its_still_with_it() {
    let dir = temp_dir("thumb-delete");
    let clip = write_clip(&dir, "thumb-deleted.mp4", 32);
    write_thumbnail(&dir, &clip, &jpeg()).unwrap();

    delete(&dir, &clip).unwrap();

    assert!(!thumbnail_path(&clip).exists(), "a still for a clip that is gone");
}

#[test]
fn a_still_travels_with_a_renamed_clip() {
    let dir = temp_dir("thumb-rename");
    let clip = write_clip(&dir, "1787_clip.mp4", 32);
    write_thumbnail(&dir, &clip, &jpeg()).unwrap();

    let renamed = rename(&dir, &clip, "keeper").unwrap();

    assert!(thumbnail_path(&renamed).exists(), "the still stayed behind");
    assert!(!thumbnail_path(&clip).exists());
    assert!(list(&dir).unwrap()[0].thumbnail.is_some());
}

#[test]
fn renaming_moves_the_clip_and_its_sidecar() {
    let dir = temp_dir("rename");
    let clip = write_clip(&dir, "1787_clip.mp4", 32);
    write_details(&clip, &details_with(vec![track("Mix", false, vec![1, 2, 3])])).unwrap();

    let renamed = rename(&dir, &clip, "insane clutch").unwrap();

    assert_eq!(renamed, dir.join("insane clutch.mp4"));
    assert!(renamed.exists(), "the clip should be at its new name");
    assert!(!clip.exists(), "and gone from the old one");
    assert!(
        read_details(&renamed).is_some(),
        "the sidecar should have come along",
    );
    assert!(!details_path(&clip).exists(), "and not been left behind");
}

#[test]
fn renaming_a_clip_without_a_sidecar_is_fine() {
    let dir = temp_dir("rename-bare");
    let clip = write_clip(&dir, "1787_clip.mp4", 32);

    let renamed = rename(&dir, &clip, "no sidecar").unwrap();
    assert!(renamed.exists());
    assert!(read_details(&renamed).is_none());
}

#[test]
fn renaming_onto_an_existing_clip_is_refused() {
    let dir = temp_dir("rename-clash");
    let clip = write_clip(&dir, "one.mp4", 32);
    write_clip(&dir, "two.mp4", 64);

    assert!(rename(&dir, &clip, "two").is_err());
    assert!(clip.exists(), "the clip must survive a refused rename");
    assert_eq!(
        std::fs::read(dir.join("two.mp4")).unwrap().len(),
        64,
        "and must not have overwritten the other one",
    );
}

#[test]
fn renaming_a_clip_to_its_own_name_is_a_no_op() {
    let dir = temp_dir("rename-same");
    let clip = write_clip(&dir, "keeper.mp4", 32);

    assert_eq!(rename(&dir, &clip, "keeper").unwrap(), clip);
    assert!(clip.exists());
}

#[test]
fn renaming_outside_the_clip_folder_is_refused() {
    let dir = temp_dir("rename-escape");
    let outside = temp_dir("rename-escape-target");
    let stranger = write_clip(&outside, "stranger.mp4", 16);

    assert!(rename(&dir, &stranger, "mine").is_err());
    assert!(stranger.exists());
}

#[test]
fn marking_a_clip_survives_a_round_trip() {
    let dir = temp_dir("favourite");
    let clip = write_clip(&dir, "mark-roundtrip.mp4", 32);

    set_favourite(&dir, &clip, true).unwrap();
    assert!(list(&dir).unwrap()[0].favourite);

    set_favourite(&dir, &clip, false).unwrap();
    assert!(!list(&dir).unwrap()[0].favourite);
}

#[test]
fn marking_a_clip_that_has_details_keeps_them() {
    let dir = temp_dir("favourite-details");
    let clip = write_clip(&dir, "mark-keeps.mp4", 32);
    write_details(&clip, &details_with(vec![track("Mix", false, vec![9])])).unwrap();

    set_favourite(&dir, &clip, true).unwrap();

    let details = read_details(&clip).unwrap();
    assert!(details.favourite);
    assert_eq!(details.duration_seconds, 10.0, "the length must not be lost");
    assert_eq!(details.audio_tracks.len(), 1, "nor the waveforms");
}

#[test]
fn a_mark_travels_with_a_renamed_clip() {
    let dir = temp_dir("favourite-rename");
    let clip = write_clip(&dir, "1787_clip.mp4", 32);
    set_favourite(&dir, &clip, true).unwrap();

    let renamed = rename(&dir, &clip, "keeper").unwrap();
    assert!(read_details(&renamed).unwrap().favourite);
}

#[test]
fn a_length_of_zero_is_reported_as_no_length() {
    let dir = temp_dir("favourite-only-sidecar");
    let clip = write_clip(&dir, "old.mp4", 32);

    set_favourite(&dir, &clip, true).unwrap();

    assert_eq!(list(&dir).unwrap()[0].duration_seconds, None);
}

#[test]
fn a_length_is_reported_when_the_sidecar_has_one() {
    let dir = temp_dir("length");
    let clip = write_clip(&dir, "length-known.mp4", 32);
    write_details(&clip, &details_with(Vec::new())).unwrap();

    assert_eq!(list(&dir).unwrap()[0].duration_seconds, Some(10.0));
}

#[test]
fn a_zero_limit_disables_cleanup() {
    let dir = temp_dir("nolimit");
    write_clip(&dir, "a.mp4", 1024);
    assert!(enforce_limit(&dir, 0, &[]).unwrap().is_empty());
    assert_eq!(list(&dir).unwrap().len(), 1);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn deleting_outside_the_clip_folder_is_refused() {
    let dir = temp_dir("guard");
    let outside = std::env::temp_dir().join("nrc-not-a-clip.mp4");
    std::fs::write(&outside, b"x").unwrap();

    let result = delete(&dir, &outside);
    assert!(result.is_err(), "a path outside the folder must be refused");
    assert!(outside.exists(), "and the file must still be there");

    let _ = std::fs::remove_file(&outside);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn deleting_a_non_mp4_is_refused() {
    let dir = temp_dir("ext");
    let path = write_clip(&dir, "important.txt", 10);
    assert!(delete(&dir, &path).is_err());
    assert!(path.exists());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_trim_is_written_beside_the_original() {
    let dir = temp_dir("trim-name");
    let source = write_clip(&dir, "1787099385_clip.mp4", 10);

    let destination = trimmed_destination(&dir, &source).unwrap();
    assert_eq!(
        destination.file_name().unwrap(),
        "1787099385_clip_trimmed.mp4"
    );
    assert!(source.exists(), "the original must be left alone");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_second_trim_does_not_overwrite_the_first() {
    let dir = temp_dir("trim-twice");
    let source = write_clip(&dir, "clip.mp4", 10);
    write_clip(&dir, "clip_trimmed.mp4", 10);

    let destination = trimmed_destination(&dir, &source).unwrap();
    assert_eq!(destination.file_name().unwrap(), "clip_trimmed2.mp4");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_suffix_does_not_pile_up() {
    let dir = temp_dir("trim-suffix");
    let already = write_clip(&dir, "clip_trimmed.mp4", 10);

    let destination = trimmed_destination(&dir, &already).unwrap();
    assert_eq!(destination.file_name().unwrap(), "clip_trimmed2.mp4");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_suffix_inside_the_name_is_not_cut_off() {
    let dir = temp_dir("suffix-mid-name");
    let clip = write_clip(&dir, "my_edited_run.mp4", 10);

    let destination =
        shaped_destination(&dir, &clip, norisk_ipc::ClipShape::Original).unwrap();
    assert_eq!(destination.file_name().unwrap(), "my_edited_run_edited.mp4");
}

#[test]
fn a_numbered_export_is_named_after_its_original() {
    let dir = temp_dir("suffix-numbered");
    let second = write_clip(&dir, "clip_trimmed3.mp4", 10);

    let destination = trimmed_destination(&dir, &second).unwrap();
    assert_eq!(destination.file_name().unwrap(), "clip_trimmed.mp4");
}

#[test]
fn two_quick_exports_of_one_clip_get_different_names() {
    let dir = temp_dir("reserve");
    let clip = write_clip(&dir, "rush.mp4", 10);

    let first = trimmed_destination(&dir, &clip).unwrap();
    let second = trimmed_destination(&dir, &clip).unwrap();
    assert_ne!(first, second, "the engine has not written either file yet");

    release_destination(&first);
    assert_eq!(trimmed_destination(&dir, &clip).unwrap(), first);
}

#[test]
fn a_mapped_drive_path_is_handed_out_as_a_plain_share() {
    assert_eq!(
        plain(PathBuf::from("\\\\?\\UNC\\server\\share\\clips\\a.mp4")),
        PathBuf::from("\\\\server\\share\\clips\\a.mp4"),
    );
    assert_eq!(
        plain(PathBuf::from("\\\\?\\C:\\clips\\a.mp4")),
        PathBuf::from("C:\\clips\\a.mp4"),
    );
}

#[test]
fn a_video_with_only_a_still_or_a_mark_is_not_the_launchers() {
    let dir = temp_dir("managed-foreign");
    let holiday = write_clip(&dir, "holiday.mp4", 32);
    write_thumbnail(&dir, &holiday, &jpeg()).unwrap();
    set_favourite(&dir, &holiday, true).unwrap();
    set_favourite(&dir, &holiday, false).unwrap();

    let listed = list(&dir).unwrap();
    assert!(!listed[0].managed, "the storage limit could otherwise delete it");
}

fn managed_clip(dir: &Path, name: &str, bytes: usize, age_seconds: u64) -> PathBuf {
    let clip = write_clip(dir, name, bytes);
    write_details(&clip, &details_with(Vec::new())).unwrap();
    let when = SystemTime::now() - std::time::Duration::from_secs(age_seconds);
    std::fs::File::options().write(true).open(&clip).unwrap().set_modified(when).unwrap();
    clip
}

#[test]
fn an_exported_clip_is_the_launchers_and_keeps_the_game() {
    let dir = temp_dir("managed-export");
    let source = write_clip(&dir, "fight.mp4", 32);
    let mut details = details_with(Vec::new());
    details.game = Some("Minecraft".into());
    write_details(&source, &details).unwrap();
    let path = write_clip(&dir, "fight_vertical.mp4", 16);

    let exported = norisk_ipc::ExportedClip {
        path: path.clone(),
        source,
        width: 720,
        height: 1280,
        duration_seconds: 5.0,
        size_bytes: 16,
    };
    write_details(&path, &describe_export(&exported)).unwrap();

    let listed = list(&dir).unwrap();
    let export = listed.iter().find(|c| same_name(&c.path, &path)).unwrap();
    assert!(export.managed, "the storage limit must be able to clear exports too");
    assert_eq!(read_details(&path).unwrap().game.as_deref(), Some("Minecraft"));
}

#[test]
fn a_clip_being_exported_survives_the_storage_limit() {
    let dir = temp_dir("busy-source");
    let source = managed_clip(&dir, "old.mp4", 100, 600);
    managed_clip(&dir, "new.mp4", 100, 60);
    let gif = gif_destination(&dir, &source).unwrap();

    let removed = enforce_bytes(&dir, 150, &[], 0).unwrap();
    assert!(
        !removed.iter().any(|path| same_name(path, &source)) && source.exists(),
        "the source of a running export was deleted"
    );

    release_destination(&gif);
    managed_clip(&dir, "newer.mp4", 100, 0);
    let removed = enforce_bytes(&dir, 150, &[], 0).unwrap();
    assert!(removed.iter().any(|path| same_name(path, &source)), "once the export is done the source is fair game");
}

#[test]
fn gifs_count_against_the_storage_limit() {
    let dir = temp_dir("gif-budget");
    let oldest = managed_clip(&dir, "a.mp4", 100, 600);
    managed_clip(&dir, "b.mp4", 100, 60);
    write_clip(&dir, "b.gif", 100);

    let removed = enforce_bytes(&dir, 250, &[], 0).unwrap();
    assert_eq!(removed.len(), 1, "200 B of clips and 100 B of GIFs are over 250 B");
    assert!(same_name(&removed[0], &oldest));
    assert!(dir.join("b.gif").exists(), "GIFs themselves are never deleted");
}

#[test]
fn a_recorded_clip_is_the_launchers() {
    let dir = temp_dir("managed-own");
    let clip = write_clip(&dir, "recorded.mp4", 32);
    write_details(&clip, &details_with(Vec::new())).unwrap();
    set_favourite(&dir, &clip, true).unwrap();
    set_favourite(&dir, &clip, false).unwrap();

    assert!(list(&dir).unwrap()[0].managed);
}

fn roundabout(dir: &Path) -> PathBuf {
    std::fs::create_dir_all(dir.join("sub")).unwrap();
    dir.join("sub").join("..")
}

fn plant_details(clip: &Path, details: &ClipDetails) -> PathBuf {
    std::fs::create_dir_all(meta_dir()).unwrap();
    let path = meta_path(clip, "nrc.json");
    std::fs::write(&path, serde_json::to_vec(details).unwrap()).unwrap();
    path
}

#[test]
fn details_filed_under_another_spelling_of_the_folder_are_taken_over() {
    let dir = temp_dir("adopt");
    write_clip(&dir, "adopted.mp4", 32);
    let given = roundabout(&dir);
    let old = plant_details(&given.join("adopted.mp4"), &details_with(Vec::new()));

    let listed = list(&given).unwrap();

    assert_eq!(listed[0].duration_seconds, Some(10.0));
    assert!(listed[0].managed);
    assert!(!old.exists(), "the details moved rather than being copied");
}

#[test]
fn taking_over_never_overwrites_what_is_already_filed() {
    let dir = temp_dir("adopt-kept");
    let clip = write_clip(&dir, "kept.mp4", 32);
    write_details(&clip, &ClipDetails { favourite: true, ..details_with(Vec::new()) })
        .unwrap();
    let given = roundabout(&dir);
    let old = plant_details(
        &given.join("kept.mp4"),
        &ClipDetails { duration_seconds: 99.0, ..details_with(Vec::new()) },
    );

    let listed = list(&given).unwrap();

    assert!(listed[0].favourite);
    assert_eq!(listed[0].duration_seconds, Some(10.0));
    assert!(old.exists());
}

#[test]
fn a_clip_is_filed_the_same_however_its_path_is_written() {
    let dir = temp_dir("same-filing");
    let clip = write_clip(&dir, "same.mp4", 32);
    write_details(&roundabout(&dir).join("same.mp4"), &details_with(Vec::new())).unwrap();

    assert!(read_details(&clip).is_some());
    assert_eq!(details_path(&clip), details_path(&dir.join(".").join("same.mp4")));
}

#[test]
fn a_clip_can_be_renamed_to_a_different_case() {
    let dir = temp_dir("rename-case");
    let clip = write_clip(&dir, "funny.mp4", 32);
    write_details(&clip, &details_with(Vec::new())).unwrap();

    let renamed = rename(&dir, &clip, "Funny").unwrap();

    assert_eq!(renamed.file_name().unwrap(), "Funny.mp4");
    let names: Vec<_> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name()).collect();
    assert_eq!(names, ["Funny.mp4"]);
    assert!(read_details(&renamed).is_some());
}

#[test]
fn renaming_onto_another_clip_is_still_refused() {
    let dir = temp_dir("rename-taken");
    let clip = write_clip(&dir, "one.mp4", 32);
    write_clip(&dir, "two.mp4", 32);
    assert!(rename(&dir, &clip, "two").is_err());
}

#[test]
fn clips_moved_to_a_new_folder_keep_their_details() {
    let old = temp_dir("moved-from");
    let new = temp_dir("moved-to");
    let clip = write_clip(&old, "kept.mp4", 32);
    let mut details = details_with(Vec::new());
    details.favourite = true;
    write_details(&clip, &details).unwrap();
    let moved = new.join("kept.mp4");
    std::fs::rename(&clip, &moved).unwrap();
    assert!(read_details(&moved).is_none());

    adopt_folder(&new, &old);

    assert!(read_details(&moved).unwrap().favourite);
    assert!(list(&new).unwrap()[0].managed);
}

#[test]
fn same_named_clips_in_different_folders_do_not_share_details() {
    let one = temp_dir("share-one");
    let other = temp_dir("share-other");
    let first = write_clip(&one, "twin.mp4", 32);
    let second = write_clip(&other, "twin.mp4", 32);
    write_details(&first, &details_with(Vec::new())).unwrap();

    assert!(read_details(&second).is_none());
    assert_ne!(details_path(&first), details_path(&second));
}

#[test]
fn a_source_outside_the_clip_folder_is_refused() {
    let dir = temp_dir("trim-escape");
    let outside = std::env::temp_dir().join("nrc-not-a-clip-to-trim.mp4");
    std::fs::write(&outside, [0u8; 4]).unwrap();

    assert!(trimmed_destination(&dir, &outside).is_err());

    let _ = std::fs::remove_file(&outside);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_draft_comes_back_as_it_was_and_can_be_forgotten() {
    let dir = temp_dir("draft-roundtrip");
    let clip = write_clip(&dir, "fight.mp4", 10);
    assert_eq!(read_draft(&dir, &clip).unwrap(), None);

    let draft = serde_json::json!({ "version": 1, "doc": { "start": 1.5 } });
    write_draft(&dir, &clip, &draft).unwrap();
    assert_eq!(read_draft(&dir, &clip).unwrap(), Some(draft));

    forget_draft(&dir, &clip).unwrap();
    forget_draft(&dir, &clip).unwrap();
    assert_eq!(read_draft(&dir, &clip).unwrap(), None);
}

#[test]
fn a_draft_follows_a_renamed_clip_and_goes_with_a_deleted_one() {
    let dir = temp_dir("draft-travels");
    let clip = write_clip(&dir, "before.mp4", 10);
    write_draft(&dir, &clip, &serde_json::json!({ "version": 1 })).unwrap();

    let renamed = rename(&dir, &clip, "after").unwrap();
    assert!(read_draft(&dir, &renamed).unwrap().is_some());

    let sidecar = draft_path(&renamed);
    delete(&dir, &renamed).unwrap();
    assert!(!sidecar.exists());
}

#[test]
fn a_draft_for_a_foreign_file_or_of_absurd_size_is_refused() {
    let dir = temp_dir("draft-guard");
    let elsewhere = temp_dir("draft-elsewhere");
    let foreign = write_clip(&elsewhere, "foreign.mp4", 10);
    assert!(write_draft(&dir, &foreign, &serde_json::json!({})).is_err());

    let clip = write_clip(&dir, "fight.mp4", 10);
    let huge = serde_json::json!("x".repeat(MAX_DRAFT_BYTES));
    assert!(write_draft(&dir, &clip, &huge).is_err());
}

#[test]
fn an_unreadable_draft_counts_as_none() {
    let dir = temp_dir("draft-broken");
    let clip = write_clip(&dir, "fight.mp4", 10);
    write_draft(&dir, &clip, &serde_json::json!({})).unwrap();
    std::fs::write(draft_path(&clip), b"{\"version\":").unwrap();
    assert_eq!(read_draft(&dir, &clip).unwrap(), None);
}

#[test]
fn an_unfinished_edit_shelters_its_clip_from_the_storage_limit_for_a_month() {
    let dir = temp_dir("draft-shelter");
    let edited = managed_clip(&dir, "old.mp4", 100, 600);
    managed_clip(&dir, "new.mp4", 100, 60);
    write_draft(&dir, &edited, &serde_json::json!({})).unwrap();

    enforce_bytes(&dir, 150, &[], 0).unwrap();
    assert!(edited.exists(), "the clip of an unfinished edit was deleted");

    let stale = SystemTime::now() - DRAFT_SHELTER - std::time::Duration::from_secs(60);
    std::fs::File::options().write(true).open(draft_path(&edited)).unwrap().set_modified(stale).unwrap();
    managed_clip(&dir, "newer.mp4", 100, 0);
    enforce_bytes(&dir, 150, &[], 0).unwrap();
    assert!(!edited.exists(), "a forgotten draft must not keep its clip forever");
}

fn marker(at_seconds: f64) -> ClipMarker {
    ClipMarker { kind: MarkerKind::Kill, at_seconds, label: Some("Alex".into()) }
}

#[test]
fn cutting_a_clip_moves_its_markers_and_drops_those_outside() {
    let details = ClipDetails {
        markers: vec![marker(1.0), marker(2.5), marker(6.0), marker(9.0)],
        ..details_with(Vec::new())
    };
    assert_eq!(details.sliced(2.5, 7.0).markers, vec![marker(0.0), marker(3.5)]);
    assert!(details.sliced(9.5, 10.0).markers.is_empty());
}

#[test]
fn details_from_before_there_were_markers_still_open() {
    let old = r#"{"durationSeconds":10.0,"width":1920,"height":1080,"fps":60,"peakStepMs":20,"audioTracks":[],"favourite":true}"#;
    let details: ClipDetails = serde_json::from_str(old).unwrap();
    assert!(details.markers.is_empty());
    assert!(details.favourite);

    let marked = ClipDetails { markers: vec![marker(1.5)], ..details };
    let json = serde_json::to_value(&marked).unwrap();
    assert_eq!(json["markers"], serde_json::json!([{ "kind": "kill", "atSeconds": 1.5, "label": "Alex" }]));
    let back: ClipDetails = serde_json::from_value(json).unwrap();
    assert_eq!(back.markers, marked.markers);
}

#[test]
fn a_rendered_export_carries_no_markers() {
    let dir = temp_dir("export-markers");
    let clip = write_clip(&dir, "a.mp4", 10);
    let details = ClipDetails { markers: vec![marker(1.0)], ..details_with(Vec::new()) };
    write_details(&clip, &details).unwrap();
    let described = describe_export(&norisk_ipc::ExportedClip {
        path: dir.join("b.mp4"),
        source: clip,
        width: 1080,
        height: 1920,
        duration_seconds: 5.0,
        size_bytes: 1,
    });
    assert!(described.markers.is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}
