use std::sync::{Arc, Mutex};

use norisk_voice::audio::SAMPLE_RATE;
use norisk_voice::resample::{capture_at, playback_at};

const DEVICE_RATES: [u32; 7] = [8_000, 16_000, 24_000, 32_000, 44_100, 48_000, 96_000];

fn tone(rate: u32, frequency: f64, samples: usize) -> Vec<i16> {
    (0..samples).map(|i| ((i as f64 * frequency * std::f64::consts::TAU / f64::from(rate)).sin() * 10_000.0) as i16).collect()
}

fn loudness_at(rate: u32, frequency: f64, pcm: &[i16]) -> f64 {
    let (mut re, mut im) = (0.0, 0.0);
    for (i, &sample) in pcm.iter().enumerate() {
        let angle = i as f64 * frequency * std::f64::consts::TAU / f64::from(rate);
        re += f64::from(sample) * angle.cos();
        im += f64::from(sample) * angle.sin();
    }
    2.0 * re.hypot(im) / pcm.len() as f64
}

fn captured(rate: u32, pcm: &[i16], chunk: usize) -> Vec<i16> {
    let heard = Arc::new(Mutex::new(Vec::new()));
    let sink = heard.clone();
    let mut capture = capture_at(rate, Box::new(move |pcm| sink.lock().unwrap().extend_from_slice(pcm)));
    pcm.chunks(chunk).for_each(&mut capture);
    let heard = heard.lock().unwrap().clone();
    heard
}

fn played(rate: u32, frequency: f64, samples: usize) -> Vec<i16> {
    let source = tone(SAMPLE_RATE as u32, frequency, SAMPLE_RATE as usize * 2);
    let mut position = 0;
    let mut playback = playback_at(
        rate,
        Box::new(move |out| {
            out.copy_from_slice(&source[position..position + out.len()]);
            position += out.len();
        }),
    );
    let mut out = vec![0i16; samples];
    out.chunks_mut(441).for_each(&mut playback);
    out
}

#[test]
fn a_microphone_at_any_rate_keeps_length_pitch_and_loudness() {
    for rate in DEVICE_RATES {
        let heard = captured(rate, &tone(rate, 1_000.0, rate as usize), 137);
        assert!(heard.len().abs_diff(SAMPLE_RATE as usize) < 200, "{rate} Hz gave {} samples", heard.len());
        let loudness = loudness_at(SAMPLE_RATE as u32, 1_000.0, &heard[2_400..45_600]);
        assert!((loudness - 10_000.0).abs() < 200.0, "{rate} Hz gave loudness {loudness}");
    }
}

#[test]
fn a_speaker_at_any_rate_keeps_pitch_and_loudness() {
    for rate in DEVICE_RATES {
        let heard = played(rate, 1_000.0, rate as usize);
        let edge = rate as usize / 20;
        let loudness = loudness_at(rate, 1_000.0, &heard[edge..rate as usize - edge]);
        assert!((loudness - 10_000.0).abs() < 200.0, "{rate} Hz gave loudness {loudness}");
    }
}

#[test]
fn tones_a_slow_speaker_cannot_play_do_not_turn_into_noise() {
    let heard = played(16_000, 12_000.0, 16_000);
    assert!(loudness_at(16_000, 4_000.0, &heard[800..15_200]) < 50.0);
}

#[test]
fn full_volume_does_not_wrap_around() {
    let heard = captured(16_000, &vec![i16::MAX; 1_600], 160);
    assert!(heard[200..].iter().all(|&sample| sample > 32_000));
}
