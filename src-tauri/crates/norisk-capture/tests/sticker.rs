#![cfg(any(windows, target_os = "linux"))]

use std::path::PathBuf;

use norisk_capture::music::MediaFault;
use norisk_capture::overlay::{Channel, Plane, Rect, Stamps};
use norisk_capture::render::render;
use norisk_capture::sticker::{contain, load, Picture};
use norisk_ipc::{ClipOverlay, ClipShape, ExportVerticalRequest, OverlayKind};

fn temp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("nrc-sticker-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir.join(name)
}

fn png(name: &str, size: (u32, u32), pixel: impl Fn(u32, u32) -> [u8; 4]) -> PathBuf {
    let path = temp(name);
    let mut encoder = png::Encoder::new(std::fs::File::create(&path).unwrap(), size.0, size.1);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let data: Vec<u8> = (0..size.1).flat_map(|y| (0..size.0).map(move |x| (x, y))).flat_map(|(x, y)| pixel(x, y)).collect();
    encoder.write_header().unwrap().write_image_data(&data).unwrap();
    path
}

fn overlay(image: PathBuf) -> ClipOverlay {
    ClipOverlay {
        kind: OverlayKind::Sticker { image },
        left: 0.25,
        top: 0.25,
        width: 0.5,
        height: 0.5,
        start_seconds: 1.0,
        end_seconds: 2.0,
    }
}

#[test]
fn a_picture_keeps_its_shape_in_the_middle_of_its_box() {
    assert_eq!(contain((100, 50), (200, 200)), (0, 50, 200, 100));
    assert_eq!(contain((50, 100), (200, 200)), (50, 0, 100, 200));
    assert_eq!(contain((512, 512), (30, 30)), (0, 0, 30, 30));
    assert_eq!(contain((1000, 1), (10, 10)), (0, 4, 10, 1));
    assert_eq!(contain((0, 5), (10, 10)), (0, 0, 0, 0));
}

#[test]
fn invisible_pixels_never_tint_the_edge() {
    let rgba: Vec<u8> = (0..64 * 64)
        .flat_map(|at| if at % 64 < 32 { [0, 0, 0, 255] } else { [255, 255, 255, 0] })
        .collect();
    let picture = Picture::new((64, 64), &rgba);
    let (alpha, luma) = picture.pressed(21, 21, Channel::Luma);
    let edge: Vec<usize> = (0..alpha.len()).filter(|&at| alpha[at] > 0).collect();
    assert!(edge.iter().any(|&at| alpha[at] < 255), "there is no soft edge to look at");
    for at in edge {
        assert!(luma[at] <= 18, "black turned grey: {}", luma[at]);
    }
}

#[test]
fn a_half_see_through_sticker_mixes_with_the_picture() {
    let path = png("half.png", (8, 8), |x, _| [255, 255, 255, if x < 4 { 128 } else { 0 }]);
    let one = overlay(path);
    let mut stamps = Stamps::with_pictures(std::slice::from_ref(&one)).unwrap();
    let mut data = vec![16u8; 16 * 16];
    let mut plane = Plane { data: &mut data, stride: 16, width: 16, height: 16, channel: Channel::Luma };
    stamps.apply(0, &mut plane, Rect { left: 4, top: 4, width: 8, height: 8 }, &one.kind);
    assert!((i32::from(data[5 * 16 + 5]) - 126).abs() <= 2, "{}", data[5 * 16 + 5]);
    assert_eq!(data[5 * 16 + 11], 16, "the empty half was painted");
    assert_eq!(data[0], 16);
}

#[test]
fn a_missing_or_broken_picture_is_an_error() {
    let broken = temp("broken.png");
    std::fs::write(&broken, b"\x89PNG\r\n\x1a\nnothing").unwrap();
    for path in [temp("nowhere.png"), broken] {
        assert!(load(&path).is_err());
        assert!(Stamps::with_pictures(&[overlay(path)]).is_err());
    }
}

fn request(name: &str, image: PathBuf) -> ExportVerticalRequest {
    ExportVerticalRequest {
        source: std::env::var("NRC_TEST_CLIP").unwrap().into(),
        destination: temp(name),
        shape: ClipShape::Original,
        end_seconds: Some(4.0),
        overlays: vec![overlay(image)],
        ..Default::default()
    }
}

#[test]
#[ignore = "needs a real clip in NRC_TEST_CLIP"]
fn a_sticker_is_rendered_and_a_missing_one_named() {
    let art = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../stickers/crown.png");
    let made = render(&request("crown.mp4", art), |_, _| Ok(())).unwrap();
    assert!((made.duration_seconds - 4.0).abs() < 0.1);

    let error = render(&request("gone.mp4", temp("nowhere.png")), |_, _| Ok(())).unwrap_err();
    assert!(error.is::<MediaFault>(), "{error:#}");
}
