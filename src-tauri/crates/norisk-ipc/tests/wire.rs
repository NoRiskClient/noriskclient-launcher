use std::path::PathBuf;

use norisk_ipc::*;

#[test]
fn capture_methods_keep_the_text_older_launchers_and_analytics_know() {
    let text = |method| serde_json::to_string(&method).unwrap();
    assert_eq!(text(CaptureMethod::GraphicsHook), r#""graphics hook""#);
    assert_eq!(text(CaptureMethod::WindowCapture), r#""window capture""#);
    assert_eq!(text(CaptureMethod::ScreenCapture), r#""screen capture""#);
    assert_eq!(text(CaptureMethod::ScreenCaptureKit), r#""screencapturekit""#);

    let read = |raw: &str| serde_json::from_str::<CaptureMethod>(raw).unwrap();
    assert_eq!(read(r#""graphics hook""#), CaptureMethod::GraphicsHook);
    assert_eq!(read(r#""window capture""#), CaptureMethod::WindowCapture);
    assert_eq!(read(r#""screen capture""#), CaptureMethod::ScreenCapture);
    assert_eq!(read(r#""screencapturekit""#), CaptureMethod::ScreenCaptureKit);
    assert_eq!(read(r#""some future method""#), CaptureMethod::Unknown);
}

#[test]
fn a_report_from_a_newer_engine_with_an_unknown_capture_method_still_parses() {
    let line = r#"{"type":"status","state":"buffering","buffer_fill_seconds":1.0,"buffer_bytes":10,"capture_fps":60.0,"encode_fps":60.0,"dropped_frames":0,"encode_latency_ms_p99":0.0,"capture_method":"desktop duplication"}"#;

    let CaptureToLauncher::Status(report) = decode_line(line).expect("parses") else {
        panic!("not a status report");
    };
    assert_eq!(report.capture_method, Some(CaptureMethod::Unknown));
}

#[test]
fn edit_spans_from_a_newer_editor_with_extra_fields_still_parse() {
    let span: Span = serde_json::from_str(r#"{"startSeconds":1.0,"endSeconds":2.0,"label":"x"}"#).unwrap();
    assert_eq!(span, Span { start_seconds: 1.0, end_seconds: 2.0 });

    let cut: TrackCut =
        serde_json::from_str(r#"{"stream":1,"startSeconds":1.0,"endSeconds":2.0,"fade":true}"#).unwrap();
    assert_eq!(cut, TrackCut { stream: 1, start_seconds: 1.0, end_seconds: 2.0 });

    let level: TrackLevel = serde_json::from_str(r#"{"stream":2,"volume":80,"pan":0.5}"#).unwrap();
    assert_eq!((level.stream, level.volume), (2, 80));
}

#[test]
fn a_report_without_the_active_pairing_still_parses() {
    let line = r#"{"type":"status","state":"buffering","buffer_fill_seconds":1.0,"buffer_bytes":10,"capture_fps":60.0,"encode_fps":60.0,"dropped_frames":0,"encode_latency_ms_p99":0.0}"#;

    let CaptureToLauncher::Status(report) = decode_line(line).expect("parses") else {
        panic!("not a status report");
    };
    assert_eq!(report.active_codec, None);
    assert_eq!(report.active_encoder, None);
}

#[test]
fn tolerates_crlf_and_missing_newline() {
    let raw = serde_json::to_string(&LauncherToCapture::DetachWindow).unwrap();
    let bare: LauncherToCapture = decode_line(&raw).unwrap();
    let crlf: LauncherToCapture = decode_line(&format!("{raw}\r\n")).unwrap();
    assert_eq!(bare, LauncherToCapture::DetachWindow);
    assert_eq!(crlf, LauncherToCapture::DetachWindow);
}

#[test]
fn strings_with_newlines_stay_on_one_line() {
    let msg = CaptureToLauncher::Error(CaptureError {
        code: ErrorCode::Internal,
        message: "line one\nline two".into(),
        recoverable: true,
        source: None,
        destination: None,
    });

    let line = encode_line(&msg).unwrap();
    assert_eq!(line.matches('\n').count(), 1);

    let back: CaptureToLauncher = decode_line(&line).unwrap();
    assert_eq!(back, msg);
}

#[test]
fn an_error_names_the_clip_it_failed_on_as_a_plain_path() {
    let failed = CaptureToLauncher::Error(CaptureError {
        code: ErrorCode::ClipWrite,
        message: "disk full".into(),
        recoverable: true,
        source: Some(PathBuf::from("C:/clips/fight.mp4")),
        destination: None,
    });

    let wire: serde_json::Value = serde_json::to_value(&failed).unwrap();
    assert_eq!(wire["source"], "C:/clips/fight.mp4");
    assert_eq!(decode_line::<CaptureToLauncher>(&encode_line(&failed).unwrap()).unwrap(), failed);
}

#[test]
fn an_error_without_a_clip_leaves_the_source_off_and_older_errors_still_parse() {
    let general = CaptureToLauncher::Error(CaptureError {
        code: ErrorCode::Internal,
        message: "boom".into(),
        recoverable: true,
        source: None,
        destination: None,
    });
    let wire: serde_json::Value = serde_json::to_value(&general).unwrap();
    assert!(wire.get("source").is_none());
    assert!(wire.get("destination").is_none());

    let older: CaptureToLauncher = decode_line(
        r#"{"type":"error","code":"internal","message":"boom","recoverable":true}"#,
    )
    .unwrap();
    assert_eq!(older, general);
}

#[test]
fn a_failed_export_names_the_file_it_was_writing() {
    let failed = CaptureToLauncher::Error(CaptureError {
        code: ErrorCode::ClipWrite,
        message: "encoder gone".into(),
        recoverable: true,
        source: Some(PathBuf::from("C:/clips/fight.mp4")),
        destination: Some(PathBuf::from("C:/clips/fight.gif")),
    });

    let wire: serde_json::Value = serde_json::to_value(&failed).unwrap();
    assert_eq!(wire["destination"], "C:/clips/fight.gif");
    assert_eq!(decode_line::<CaptureToLauncher>(&encode_line(&failed).unwrap()).unwrap(), failed);
}

#[test]
fn a_preview_track_from_an_older_engine_still_parses_without_a_waveform() {
    let track: PreviewTrack =
        serde_json::from_str(r#"{"stream":0,"label":"Mix","path":"C:/tmp/a.wav"}"#).unwrap();

    assert!(track.peaks.is_empty());
    assert!(!track.adjustable);
}

#[test]
fn a_level_sent_without_an_offset_still_parses_and_sits_still() {
    let level: TrackLevel = serde_json::from_str(r#"{"stream":2,"volume":80}"#).unwrap();

    assert_eq!(level.offset_seconds, 0.0);
    assert_eq!(level.offset_ticks(90_000), 0);
    assert_eq!(level.start_seconds, None);
    assert_eq!(level.end_seconds, None);
    assert_eq!(level.window_ticks(90_000, 0), (None, None));
}

#[test]
fn a_level_speaks_camel_case_on_the_wire_like_the_other_requests() {
    let level: TrackLevel = serde_json::from_str(
        r#"{"stream":1,"volume":90,"offsetSeconds":0.5,"startSeconds":2.0,"endSeconds":8.0}"#,
    )
    .unwrap();
    assert_eq!(level.offset_seconds, 0.5);
    assert_eq!(level.start_seconds, Some(2.0));
    assert_eq!(level.end_seconds, Some(8.0));

    let written = serde_json::to_string(&level).unwrap();
    assert!(written.contains("\"offsetSeconds\""), "{written}");
    assert!(!written.contains("offset_seconds"), "{written}");
}

#[test]
fn a_removed_stretch_reads_what_the_editor_sends_and_nothing_else() {
    let span: Span =
        serde_json::from_str(r#"{"startSeconds":2.5,"endSeconds":4.0}"#).unwrap();
    assert_eq!(span, Span { start_seconds: 2.5, end_seconds: 4.0 });

    assert!(
        serde_json::from_str::<Span>(r#"{"start_seconds":2.5,"end_seconds":4.0}"#).is_err(),
        "a stretch in the wrong spelling must fail loudly, not arrive empty",
    );
}

#[test]
fn a_window_that_is_not_a_number_is_no_window_at_all() {
    let nonsense = TrackLevel {
        stream: 1,
        volume: 100,
        offset_seconds: 0.0,
        start_seconds: Some(f64::NAN),
        end_seconds: Some(f64::INFINITY),
    };

    assert!(!nonsense.has_window());
    assert!(!levels_change_anything(&[nonsense]));
    assert_eq!(nonsense.window_ticks(90_000, 0), (None, None));
}

#[test]
fn clip_reason_produces_a_filename_safe_slug() {
    assert_eq!(ClipReason::Manual.slug(), "clip");
    assert_eq!(ClipReason::Event("PLAYER_KILL".into()).slug(), "player_kill");
    assert_eq!(ClipReason::Event("bed/destroy!".into()).slug(), "bed_destroy_");
}

#[test]
fn an_export_without_framing_means_a_centred_cut_and_framing_survives_the_wire() {
    let plain: norisk_ipc::ExportVerticalRequest =
        serde_json::from_str(r#"{"source":"a.mp4","destination":"b.mp4"}"#).unwrap();
    assert_eq!((plain.focus_x, plain.focus_y, plain.backdrop), (None, None, false));

    let framed = norisk_ipc::ExportVerticalRequest {
        focus_x: Some(0.25),
        backdrop: true,
        ..plain
    };
    let line = norisk_ipc::encode_line(&framed).unwrap();
    assert_eq!(norisk_ipc::decode_line::<norisk_ipc::ExportVerticalRequest>(&line).unwrap(), framed);
}

#[test]
fn cancelling_names_the_file_that_was_being_written() {
    let line = norisk_ipc::encode_line(&LauncherToCapture::CancelExport { destination: "b.mp4".into() }).unwrap();
    assert_eq!(line.trim_end(), r#"{"type":"cancel_export","destination":"b.mp4"}"#);

    let answer: CaptureToLauncher =
        serde_json::from_str(r#"{"type":"export_cancelled","source":"a.mp4","destination":"b.mp4"}"#).unwrap();
    assert!(matches!(answer, CaptureToLauncher::ExportCancelled(_)));
}

#[test]
fn a_gif_without_an_edit_looks_as_it_always_did() {
    let request = norisk_ipc::ExportGifRequest {
        source: "a.mp4".into(),
        destination: "b.gif".into(),
        edit: None,
    };
    assert_eq!(serde_json::to_string(&request).unwrap(), r#"{"source":"a.mp4","destination":"b.gif"}"#);
}

#[test]
fn a_saved_clip_may_say_when_its_last_frame_was_recorded() {
    let older = r#"{"type":"clip_saved","path":"/a.mp4","thumbnail":null,"duration_seconds":5.0,"width":1920,"height":1080,"fps":60,"bitrate_kbps":1000,"size_bytes":10,"reason":{"type":"manual"},"created_at":"1788803479"}"#;
    let CaptureToLauncher::ClipSaved(manifest) = decode_line(older).expect("parses") else {
        panic!("not a saved clip");
    };
    assert_eq!(manifest.ended_at_ms, None);

    let newer = older.replace(r#""created_at""#, r#""ended_at_ms":1788803479250,"created_at""#);
    let CaptureToLauncher::ClipSaved(manifest) = decode_line(&newer).expect("parses") else {
        panic!("not a saved clip");
    };
    assert_eq!(manifest.ended_at_ms, Some(1_788_803_479_250));
}

#[test]
fn the_editor_reads_these_names_from_a_finished_file() {
    let clip = norisk_ipc::ExportedClip {
        path: "b.mp4".into(),
        source: "a.mp4".into(),
        width: 1920,
        height: 1080,
        duration_seconds: 8.5,
        size_bytes: 18_400_000,
    };
    let clip = serde_json::to_value(&clip).unwrap();
    assert_eq!((clip["duration_seconds"].as_f64(), clip["size_bytes"].as_u64()), (Some(8.5), Some(18_400_000)));

    let gif = norisk_ipc::ExportedGif {
        path: "b.gif".into(),
        source: "a.mp4".into(),
        width: 400,
        height: 225,
        frames: 38,
        duration_seconds: 3.0,
        size_bytes: 850_000,
        truncated: false,
    };
    let gif = serde_json::to_value(&gif).unwrap();
    assert_eq!((gif["durationSeconds"].as_f64(), gif["sizeBytes"].as_u64()), (Some(3.0), Some(850_000)));
}

#[test]
fn a_song_survives_the_wire_and_an_export_without_one_looks_as_before() {
    let plain: norisk_ipc::ExportVerticalRequest =
        serde_json::from_str(r#"{"source":"a.mp4","destination":"b.mp4"}"#).unwrap();
    assert!(plain.music.is_none());
    assert!(!norisk_ipc::encode_line(&plain).unwrap().contains("music"));

    let scored = norisk_ipc::ExportVerticalRequest {
        music: Some(norisk_ipc::MusicTrack {
            path: "song.mp3".into(),
            from_seconds: 12.5,
            volume: 60,
            fade_seconds: 2.0,
        }),
        ..plain
    };
    let line = norisk_ipc::encode_line(&scored).unwrap();
    assert!(line.contains(r#""music":{"path":"song.mp3","fromSeconds":12.5,"volume":60,"fadeSeconds":2.0}"#), "{line}");
    assert_eq!(norisk_ipc::decode_line::<norisk_ipc::ExportVerticalRequest>(&line).unwrap(), scored);
}

#[test]
fn senseless_song_settings_are_tamed() {
    let song = |from_seconds, volume, fade_seconds| norisk_ipc::MusicTrack {
        path: "song.mp3".into(),
        from_seconds,
        volume,
        fade_seconds,
    };
    let wild = song(f64::NAN, 900, f64::INFINITY);
    assert_eq!((wild.starts_at(), wild.gain(), wild.fade()), (0.0, 1.0, 0.0));
    let wild = song(-4.0, 0, 90.0);
    assert_eq!((wild.starts_at(), wild.gain(), wild.fade()), (0.0, 0.0, 10.0));
}

#[test]
fn a_sticker_reads_like_every_other_overlay() {
    let text = r#"{"kind":"sticker","image":"a.png","left":0.1,"top":0.2,"width":0.3,"height":0.4,"startSeconds":1.0,"endSeconds":2.0}"#;
    let overlay: norisk_ipc::ClipOverlay = serde_json::from_str(text).unwrap();
    assert_eq!(overlay.kind, norisk_ipc::OverlayKind::Sticker { image: "a.png".into(), motion: None });
    assert!(serde_json::to_string(&overlay).unwrap().contains(r#""kind":"sticker""#));
    assert!(!serde_json::to_string(&overlay).unwrap().contains("motion"));
}

#[test]
fn a_moving_sticker_carries_its_timing() {
    let motion = norisk_ipc::Motion { columns: 2, width: 30, height: 20, delays: vec![100, 50, 200] };
    let kind = norisk_ipc::OverlayKind::Sticker { image: "a.png".into(), motion: Some(motion.clone()) };
    let text = serde_json::to_string(&kind).unwrap();
    assert!(text.contains(r#""motion":{"columns":2,"width":30,"height":20,"delays":[100,50,200]}"#), "{text}");
    assert_eq!(serde_json::from_str::<norisk_ipc::OverlayKind>(&text).unwrap(), kind);

    let shown = |ms: u32| motion.frame_at(f64::from(ms) / 1000.0);
    assert_eq!([0, 99, 100, 149, 150, 349, 350, 449, 450].map(shown), [0, 0, 1, 1, 2, 2, 0, 0, 1]);
    assert_eq!([-1.0, f64::NAN, f64::NEG_INFINITY].map(|at| motion.frame_at(at)), [0; 3]);
    motion.frame_at(f64::INFINITY);

    assert!(motion.fits((60, 40)));
    assert!(!motion.fits((59, 40)) && !motion.fits((60, 39)));
    for broken in [
        norisk_ipc::Motion { columns: 0, ..motion.clone() },
        norisk_ipc::Motion { width: 0, ..motion.clone() },
        norisk_ipc::Motion { columns: u32::MAX, width: u32::MAX, ..motion.clone() },
        norisk_ipc::Motion { delays: vec![], ..motion.clone() },
        norisk_ipc::Motion { delays: vec![100, 0], ..motion.clone() },
    ] {
        assert!(!broken.fits((4096, 4096)), "{broken:?}");
    }
}

#[test]
fn an_export_without_effects_has_none() {
    let plain: norisk_ipc::ExportVerticalRequest =
        serde_json::from_str(r#"{"source":"a.mp4","destination":"b.mp4"}"#).unwrap();
    assert_eq!((plain.fade_in_seconds, plain.fade_out_seconds), (0.0, 0.0));
    assert!(plain.zooms.is_empty());
    assert!(plain.speeds.is_empty());
    assert!(plain.transitions.is_empty());
    assert!(plain.effects.is_empty());
}

#[test]
fn effects_are_spelled_the_way_the_mac_engine_reads_them() {
    let zoom = norisk_ipc::ZoomSpan { start_seconds: 1.0, end_seconds: 2.5, factor: 2.0, focus_x: 0.25, focus_y: 1.0 };
    let line = serde_json::to_string(&zoom).unwrap();
    assert_eq!(line, r#"{"startSeconds":1.0,"endSeconds":2.5,"factor":2.0,"focusX":0.25,"focusY":1.0}"#);

    let speed = norisk_ipc::SpeedSpan { start_seconds: 1.0, end_seconds: 2.5, rate: 0.5 };
    let line = serde_json::to_string(&speed).unwrap();
    assert_eq!(line, r#"{"startSeconds":1.0,"endSeconds":2.5,"rate":0.5}"#);

    let transition = norisk_ipc::Transition { at_seconds: 3.0, kind: norisk_ipc::TransitionKind::Crossfade, seconds: 0.5 };
    let line = serde_json::to_string(&transition).unwrap();
    assert_eq!(line, r#"{"atSeconds":3.0,"kind":"crossfade","seconds":0.5}"#);

    let effect = norisk_ipc::EffectSpan { start_seconds: 1.0, end_seconds: 2.5, kind: norisk_ipc::EffectKind::Mono, strength: 0.5 };
    let line = serde_json::to_string(&effect).unwrap();
    assert_eq!(line, r#"{"startSeconds":1.0,"endSeconds":2.5,"kind":"mono","strength":0.5}"#);
}

#[test]
fn separate_tracks_are_only_kept_when_asked_for() {
    let plain: norisk_ipc::ExportVerticalRequest =
        norisk_ipc::decode_line(r#"{"source":"a.mp4","destination":"b.mp4"}"#).unwrap();
    assert!(!plain.keep_tracks);

    let asked: norisk_ipc::ExportVerticalRequest =
        norisk_ipc::decode_line(r#"{"source":"a.mp4","destination":"b.mp4","keep_tracks":true}"#).unwrap();
    assert!(asked.keep_tracks);
}

#[test]
fn text_without_a_style_stays_plain_and_a_named_style_arrives() {
    let text = |style: &str| {
        let line = format!(r#"{{"kind":"text","content":"GG","size":48,"colour":16777215{style}}}"#);
        serde_json::from_str::<norisk_ipc::OverlayKind>(&line)
    };
    let style = |kind| match kind {
        norisk_ipc::OverlayKind::Text { style, .. } => style,
        other => panic!("{other:?} is not text"),
    };

    assert_eq!(style(text("").unwrap()), norisk_ipc::TextStyle::Plain);
    assert_eq!(style(text(r#","style":"neon""#).unwrap()), norisk_ipc::TextStyle::Neon);
    assert!(text(r#","style":"../neon""#).is_err());
}

#[test]
fn text_carries_its_emojis_and_text_without_any_looks_like_before() {
    let line = r#"{"kind":"text","content":"GG","size":48,"colour":1,"emojis":[{"text":"\ud83d\udd25","image":"a.png"}]}"#;
    let kind: norisk_ipc::OverlayKind = serde_json::from_str(line).unwrap();
    let norisk_ipc::OverlayKind::Text { emojis, .. } = &kind else {
        panic!("{kind:?} is not text");
    };
    assert_eq!((emojis[0].text.as_str(), emojis[0].image.to_str()), ("\u{1f525}", Some("a.png")));

    let bare: norisk_ipc::OverlayKind =
        serde_json::from_str(r#"{"kind":"text","content":"GG","size":48,"colour":1}"#).unwrap();
    assert!(!serde_json::to_string(&bare).unwrap().contains("emojis"));
}
