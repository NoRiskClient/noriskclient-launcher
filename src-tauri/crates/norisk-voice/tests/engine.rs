use norisk_voice::audio::{MicTest, TransmitMode, VoiceEngine, FRAME_SAMPLES};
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

#[test]
fn input_gain_zero_sends_nothing_and_meters_silence() {
    let mut engine = engine();
    engine.controls().set_input_gain(0.0);
    assert!(engine.capture(&tone(FRAME_SAMPLES * 3, 8000.0)).is_empty());
    assert!(engine.controls().level_db() <= -99.0);
}

#[test]
fn threshold_gates_quiet_speech() {
    let mut engine = engine();
    engine.controls().set_threshold_db(-3.0);
    assert!(engine.capture(&tone(FRAME_SAMPLES * 3, 2000.0)).is_empty());
    engine.controls().set_threshold_db(-60.0);
    assert_eq!(engine.capture(&tone(FRAME_SAMPLES * 3, 2000.0)).len(), 3);
}

#[test]
fn level_follows_loudness() {
    let mut engine = engine();
    engine.capture(&tone(FRAME_SAMPLES, 1000.0));
    let quiet = engine.controls().level_db();
    engine.capture(&tone(FRAME_SAMPLES, 16000.0));
    let loud = engine.controls().level_db();
    assert!(loud > quiet + 20.0, "{quiet} -> {loud}");
}

#[test]
fn output_gain_scales_what_is_heard() {
    let mut sender = engine();
    let frames = sender.capture(&tone(FRAME_SAMPLES * 6, 8000.0));
    let heard = |gain: f32| {
        let mut engine = engine();
        engine.controls().set_output_gain(gain);
        for (seq, f) in frames.iter().enumerate() {
            engine.receive(Uuid::from_u128(1), seq as i64, f.clone());
        }
        let mut out = vec![0i16; FRAME_SAMPLES * 5];
        engine.render(&mut out);
        energy(&out)
    };
    let full = heard(1.0);
    let half = heard(0.5);
    assert!((half / full - 0.5).abs() < 0.05, "{full} {half}");
    assert_eq!(heard(0.0), 0.0);
}

fn mic_test() -> MicTest {
    let test = MicTest::new();
    test.controls().set_noise_suppression(false);
    test
}

#[test]
fn mic_test_plays_the_microphone_back() {
    let mut test = mic_test();
    let input = tone(FRAME_SAMPLES * 2, 8000.0);
    test.capture(&input);
    let mut out = vec![0i16; FRAME_SAMPLES * 2];
    test.render(&mut out);
    assert_eq!(out, input);
    assert!(test.controls().level_db() > -20.0);
}

#[test]
fn mic_test_applies_gains_and_threshold() {
    let mut test = mic_test();
    test.controls().set_input_gain(0.5);
    test.controls().set_output_gain(0.5);
    test.capture(&tone(FRAME_SAMPLES, 8000.0));
    let mut out = vec![0i16; FRAME_SAMPLES];
    test.render(&mut out);
    assert!((energy(&out) / energy(&tone(FRAME_SAMPLES, 8000.0)) - 0.25).abs() < 0.02);

    let mut gated = mic_test();
    gated.controls().set_threshold_db(-3.0);
    gated.capture(&tone(FRAME_SAMPLES, 2000.0));
    let mut out = vec![1i16; FRAME_SAMPLES];
    gated.render(&mut out);
    assert!(out.iter().all(|&s| s == 0));
}

#[test]
fn mic_test_keeps_latency_bounded() {
    let mut test = mic_test();
    test.capture(&tone(FRAME_SAMPLES * 100, 8000.0));
    let mut out = vec![0i16; FRAME_SAMPLES * 20];
    test.render(&mut out);
    assert!(out[FRAME_SAMPLES * 10..].iter().all(|&s| s == 0));
}

#[test]
fn peer_gain_scales_only_that_peer_and_zero_silences_them() {
    let mut sender = engine();
    let frames = sender.capture(&tone(FRAME_SAMPLES * 6, 8000.0));
    let (quiet, other) = (Uuid::from_u128(1), Uuid::from_u128(2));
    let heard = |peer: Uuid, gain: f32| {
        let mut engine = engine();
        engine.set_peer_gain(quiet, gain);
        for (seq, f) in frames.iter().enumerate() {
            engine.receive(peer, seq as i64, f.clone());
        }
        let mut out = vec![0i16; FRAME_SAMPLES * 5];
        engine.render(&mut out);
        energy(&out)
    };
    let full = heard(quiet, 1.0);
    let half = heard(quiet, 0.5);
    assert!((half / full - 0.5).abs() < 0.05, "{full} {half}");
    assert_eq!(heard(quiet, 0.0), 0.0);
    assert_eq!(heard(other, 0.0), full);
}

#[test]
fn peer_gain_survives_the_peer_leaving_and_can_be_reset() {
    let mut sender = engine();
    let frames = sender.capture(&tone(FRAME_SAMPLES * 6, 8000.0));
    let peer = Uuid::from_u128(1);
    let mut engine = engine();
    engine.set_peer_gain(peer, 0.0);
    engine.remove_speaker(peer);
    let play = |engine: &mut VoiceEngine| {
        for (seq, f) in frames.iter().enumerate() {
            engine.receive(peer, seq as i64, f.clone());
        }
        let mut out = vec![0i16; FRAME_SAMPLES * 5];
        engine.render(&mut out);
        energy(&out)
    };
    assert_eq!(play(&mut engine), 0.0);
    engine.set_peer_gain(peer, 1.0);
    engine.remove_speaker(peer);
    assert!(play(&mut engine) > 500.0);
}
