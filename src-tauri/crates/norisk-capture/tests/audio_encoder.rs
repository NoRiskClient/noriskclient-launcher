#![cfg(windows)]

use norisk_capture::audio::encoder::{AudioEncoder, DEFAULT_BITRATE};
use norisk_capture::audio::wasapi::AudioFormat;

fn tone(frames: usize) -> Vec<f32> {
    (0..frames * 2)
        .map(|i| ((i / 2) as f32 * 0.05).sin() * 0.3)
        .collect()
}

#[test]
fn a_clock_that_steps_back_never_makes_timestamps_go_backwards() {
    let mut encoder = AudioEncoder::open(
        AudioFormat {
            sample_rate: 48_000,
            channels: 2,
        },
        DEFAULT_BITRATE,
    )
    .unwrap();

    let block = 4096;
    let span = block as i64 * 10_000_000 / 48_000;
    let mut packets = Vec::new();
    packets.extend(encoder.push(&tone(block), 0).unwrap());
    packets.extend(encoder.push(&tone(block), span - 1_000_000).unwrap());
    packets.extend(encoder.push(&tone(block), 2 * span).unwrap());
    packets.extend(encoder.finish().unwrap());

    assert!(packets.len() > 4);
    for pair in packets.windows(2) {
        assert!(
            pair[1].dts > pair[0].dts,
            "dts went from {} to {}",
            pair[0].dts,
            pair[1].dts
        );
    }
}
