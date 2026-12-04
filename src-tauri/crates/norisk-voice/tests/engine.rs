use norisk_voice::audio::{TransmitMode, VoiceEngine, FRAME_SAMPLES};
use norisk_voice::codec::{Decoder, Encoder};
use uuid::Uuid;

fn engine() -> VoiceEngine {
    let engine = VoiceEngine::new();
    engine.controls().set_noise_suppression(false);
    engine
}

fn tone(samples: usize, amplitude: f32) -> Vec<i16> {
    (0..samples).map(|i| ((i as f32 * 440.0 * std::f32::consts::TAU / 48_000.0).sin() * amplitude) as i16).collect()
}

fn energy(pcm: &[i16]) -> f64 {
    pcm.iter().map(|&s| (s as f64).abs()).sum::<f64>() / pcm.len() as f64
}

#[test]
fn opus_round_trip_keeps_frame_size() {
    let mut enc = Encoder::new().unwrap();
    let mut dec = Decoder::new().unwrap();
    let mut out = Vec::new();
    for _ in 0..5 {
        let packet = enc.encode(&tone(FRAME_SAMPLES, 8000.0)).unwrap();
        assert!(!packet.is_empty() && packet.len() <= 1275);
        out = dec.decode(Some(&packet)).unwrap();
        assert_eq!(out.len(), FRAME_SAMPLES);
    }
    assert!(energy(&out) > 1000.0);
    assert_eq!(dec.decode(None).unwrap().len(), FRAME_SAMPLES);
}

#[test]
fn encoder_rejects_wrong_frame_size() {
    assert!(Encoder::new().unwrap().encode(&[0; 100]).is_err());
}

#[test]
fn capture_frames_every_960_samples_in_voice_mode() {
    let mut engine = engine();
    assert!(engine.capture(&tone(500, 8000.0)).is_empty());
    assert_eq!(engine.capture(&tone(500 + FRAME_SAMPLES, 8000.0)).len(), 2);
}

#[test]
fn silence_and_mute_send_nothing() {
    let mut engine = engine();
    assert!(engine.capture(&vec![0; FRAME_SAMPLES * 3]).is_empty());
    engine.controls().set_muted(true);
    assert!(engine.capture(&tone(FRAME_SAMPLES * 3, 8000.0)).is_empty());
}

#[test]
fn push_to_talk_only_while_pressed() {
    let mut engine = engine();
    engine.controls().set_mode(TransmitMode::PushToTalk);
    assert!(engine.capture(&tone(FRAME_SAMPLES, 8000.0)).is_empty());
    engine.controls().set_push_to_talk(true);
    assert_eq!(engine.capture(&tone(FRAME_SAMPLES, 8000.0)).len(), 1);
    assert!(engine.controls().is_transmitting());
}

#[test]
fn received_speech_is_played_and_deafen_silences_it() {
    let mut sender = engine();
    let frames = sender.capture(&tone(FRAME_SAMPLES * 6, 8000.0));
    let mut engine = engine();
    let speaker = Uuid::from_u128(1);
    for (seq, f) in frames.iter().enumerate() {
        engine.receive(speaker, seq as i64, f.clone());
    }
    let mut out = vec![0i16; FRAME_SAMPLES * 5];
    engine.render(&mut out);
    assert!(energy(&out) > 500.0);
    assert_eq!(engine.speakers(), vec![speaker]);

    engine.controls().set_deafened(true);
    engine.receive(speaker, 10, frames[0].clone());
    let mut out = vec![1i16; FRAME_SAMPLES];
    engine.render(&mut out);
    assert!(out.iter().all(|&s| s == 0));
}

#[test]
fn noise_suppression_is_on_by_default_and_sends_less_noise() {
    let mut engine = VoiceEngine::new();
    let noise: Vec<i16> = (0..FRAME_SAMPLES * 100).map(|_| rand::random::<i16>() / 40).collect();
    let suppressed = engine.capture(&noise).len();
    let raw = self::engine().capture(&noise).len();
    assert_eq!(raw, 100);
    assert!(suppressed < raw, "{suppressed} noisy frames sent");
}
