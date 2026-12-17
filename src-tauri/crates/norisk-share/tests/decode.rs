use std::process::Command;

use norisk_share::{Decoder, LatestFrame, SystemDecoder};

const WIDTH: u32 = 320;
const HEIGHT: u32 = 180;

fn encoded_clip() -> Option<Vec<u8>> {
    let size = format!("{WIDTH}x{HEIGHT}");
    let output = Command::new("ffmpeg")
        .args(["-hide_banner", "-loglevel", "error", "-f", "lavfi", "-i", &format!("testsrc2=size={size}:rate=30"), "-frames:v", "10"])
        .args(["-c:v", "libx264", "-profile:v", "baseline", "-tune", "zerolatency", "-x264-params", "aud=1", "-pix_fmt", "yuv420p", "-f", "h264", "-"])
        .output()
        .ok()?;
    (output.status.success() && !output.stdout.is_empty()).then_some(output.stdout)
}

fn access_units(stream: &[u8]) -> Vec<&[u8]> {
    let starts: Vec<usize> = (0..stream.len().saturating_sub(4)).filter(|&i| stream[i..i + 4] == [0, 0, 0, 1] && stream[i + 4] & 0x1f == 9).collect();
    starts.iter().enumerate().map(|(n, &start)| &stream[start..starts.get(n + 1).copied().unwrap_or(stream.len())]).collect()
}

#[test]
fn decodes_an_annex_b_clip_to_rgba() {
    let Some(stream) = encoded_clip() else {
        eprintln!("ffmpeg with libx264 not found, skipping");
        return;
    };
    let units = access_units(&stream);
    assert_eq!(units.len(), 10);
    let mut decoder = SystemDecoder::new().expect("decoder");
    #[cfg(target_os = "linux")]
    decoder.load(std::time::Duration::from_secs(60)).expect("openh264");
    let frames = LatestFrame::default();
    let decoded = units.iter().filter(|unit| decoder.decode(unit, &frames).expect("decode")).count();
    assert!(decoded >= 8, "decoded {decoded} of 10");
    let (width, height, lit) = frames.read(0, |f| (f.width, f.height, f.rgba.chunks_exact(4).filter(|p| p[..3].iter().any(|&c| c > 40)).count())).expect("a frame");
    assert_eq!((width, height), (WIDTH, HEIGHT));
    assert!(lit > (WIDTH * HEIGHT / 2) as usize, "mostly black: {lit}");
}

#[test]
fn a_stream_joined_mid_gop_asks_for_a_keyframe() {
    let Some(stream) = encoded_clip() else { return };
    let units = access_units(&stream);
    let mut decoder = SystemDecoder::new().expect("decoder");
    #[cfg(target_os = "linux")]
    decoder.load(std::time::Duration::from_secs(60)).expect("openh264");
    let frames = LatestFrame::default();
    if cfg!(windows) {
        assert!(decoder.decode(units[1], &frames).is_err());
    }
    assert!(decoder.decode(units[0], &frames).is_ok());
}
