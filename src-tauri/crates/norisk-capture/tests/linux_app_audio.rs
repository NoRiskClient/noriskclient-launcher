#![cfg(target_os = "linux")]

use std::time::{Duration, Instant};

use norisk_capture::linux::app_audio::{executable_name, parent_of, samples_for, AppAudio, Apps, Client};

#[test]
fn follows_process_ancestry() {
    let me = std::process::id();
    let client = Client { pid: Some(me), binary: None };
    let parent = parent_of(me).expect("parent");
    assert!(Apps::Only(me).wants(&client));
    assert!(Apps::Only(parent).wants(&client) || parent <= 1);
    assert!(!Apps::AllBut(me).wants(&client));
    assert!(Apps::AllBut(u32::MAX).wants(&client));
    let own = executable_name(me).expect("own executable");
    assert!(!Apps::AllButExecutable(own.to_uppercase()).wants(&client));
    assert!(Apps::AllButExecutable("Discord.exe".into()).wants(&client));
}

#[test]
fn falls_back_to_the_owning_client() {
    let stream = Client { pid: None, binary: None };
    let owner = Client { pid: Some(42), binary: Some("java".into()) };
    let merged = stream.or(Some(&owner));
    assert_eq!(merged.pid, Some(42));
    assert_eq!(merged.binary.as_deref(), Some("java"));
    let own = Client { pid: Some(7), binary: None }.or(Some(&owner));
    assert_eq!(own.pid, Some(7));
}

#[test]
fn matches_binaries_case_and_exe_insensitively() {
    let client = Client { pid: None, binary: Some("Discord".into()) };
    assert!(!Apps::AllButExecutable("discord.exe".into()).wants(&client));
    assert!(!Apps::Only(1).wants(&client));
    assert!(Apps::AllBut(1).wants(&client));
}

#[test]
#[ignore = "needs a running sound server playing something"]
fn hears_programs_other_than_itself() {
    let mut audio = AppAudio::connect(Apps::AllBut(std::process::id()), Instant::now(), Duration::from_millis(20))
        .expect("connected");
    let mut chunk = vec![0f32; samples_for(20)];
    let mut loudest = 0f32;
    let started = Instant::now();
    while started.elapsed() < Duration::from_secs(3) {
        audio.next(&mut chunk).expect("chunk");
        loudest = chunk.iter().fold(loudest, |peak, sample| peak.max(sample.abs()));
    }
    println!("listening to {} streams, loudest sample {loudest}", audio.taps.len());
    assert!(!audio.taps.is_empty());
}
