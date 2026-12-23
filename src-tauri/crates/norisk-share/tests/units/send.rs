use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant};

use norisk_share::test_api::{encodable, has_sps, new_layers, resolve, rtp_time, Encode, SourceSize, Waker, SOURCE_GONE};
use norisk_share::{availability, list_sources, Availability, Layer, Quality, Share, SourceId};
use norisk_wgc::fit_output;

#[test]
fn quality_caps_fit_the_source_without_upscaling() {
    assert_eq!(fit_output((2560, 1440), Quality::FullHd30.cap()), (1920, 1080));
    assert_eq!(fit_output((854, 480), Quality::Hd30.cap()), (854, 480));
}

#[test]
fn narrow_and_flat_windows_get_bars_instead_of_a_size_encoders_refuse() {
    let low = |source| encodable(fit_output(source, Layer::LOW_CAP));
    assert_eq!(low((400, 1000)), (160, 360));
    assert_eq!(low((300, 1000)), (160, 360));
    assert_eq!(low((1920, 120)), (640, 160));
    assert_eq!(low((1920, 1080)), (640, 360));
    assert_eq!(encodable(fit_output((100, 900), Quality::Hd30.cap())), (160, 720));
}

#[test]
fn a_resized_source_is_rebuilt_once_and_only_after_it_settled() {
    let mut size = SourceSize::new((854, 480));
    let drag = [(854, 480), (900, 500), (1100, 620), (1920, 1080), (1920, 1080), (1920, 1080), (1920, 1080)];
    let rebuilt: Vec<bool> = drag.into_iter().map(|now| size.settled(now)).collect();
    assert_eq!(rebuilt, [false, false, false, false, true, false, false]);
    assert!(!size.settled((800, 600)) && !size.settled((1920, 1080)), "a short visit to another size rebuilds nothing");
}

#[test]
fn rtp_time_runs_at_ninety_khz() {
    assert_eq!(rtp_time(10_000_000), 90_000);
    assert_eq!(rtp_time(-1), 0);
}

#[test]
fn a_vanished_or_reused_source_is_refused_and_nothing_is_captured() {
    let gone = SourceId::Window { hwnd: 1, pid: 1, class: 1 };
    let reused = list_sources(None).into_iter().find_map(|s| match s.id {
        SourceId::Window { hwnd, pid, class } => Some(SourceId::Window { hwnd, pid: pid + 1, class }),
        SourceId::Screen(_) => None,
    });
    for id in [Some(gone), Some(SourceId::Screen(1)), reused].into_iter().flatten() {
        assert!(resolve(id).is_none(), "{id:?} resolved");
        let (packets, received) = mpsc::sync_channel(4);
        let encode = Encode { source: id, quality: Arc::new(AtomicU8::new(0)), layers: new_layers(), packets, waker: Waker::default(), stop: Arc::new(AtomicBool::new(false)) };
        assert_eq!(encode.run(&AtomicBool::new(false)), Err(SOURCE_GONE.to_owned()));
        assert!(received.try_recv().is_err(), "no frame left the encoder");
    }
    let share = Share::start("https://10.255.255.1:8211", "room", "token", gone, Quality::Hd30);
    let started = Instant::now();
    while share.is_running() && started.elapsed() < Duration::from_secs(2) {
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(!share.is_running());
    assert_eq!(share.failure().as_deref(), Some(SOURCE_GONE));
    assert!(started.elapsed() < Duration::from_millis(100), "refused before any thread or network");
}

#[test]
#[ignore = "needs a screen and a hardware h264 encoder"]
fn this_computer_can_share() {
    assert_eq!(availability(), Availability::Ready);
}

#[test]
#[ignore = "needs a screen and a hardware h264 encoder"]
fn the_primary_screen_encodes_to_h264_with_parameter_sets() {
    let screen = list_sources(None).into_iter().find(|s| s.primary).expect("primary screen");
    let (packets, received) = mpsc::sync_channel(64);
    let stop = Arc::new(AtomicBool::new(false));
    let encode = Encode { source: screen.id, quality: Arc::new(AtomicU8::new(Quality::FullHd60 as u8)), layers: new_layers(), packets, waker: Waker::default(), stop: stop.clone() };
    let worker = std::thread::spawn(move || encode.run(&AtomicBool::new(false)));
    let mut got = Vec::new();
    let until = Instant::now() + Duration::from_secs(3);
    while Instant::now() < until {
        if let Ok(packet) = received.recv_timeout(Duration::from_millis(100)) {
            got.push(packet);
        }
    }
    stop.store(true, Ordering::Relaxed);
    worker.join().unwrap().unwrap();
    assert!(!got.is_empty(), "no encoded frames");
    assert!(has_sps(&got[0].1.annex_b), "first frame lacks parameter sets");
    eprintln!("{} frames, first {} bytes", got.len(), got[0].1.annex_b.len());
}
