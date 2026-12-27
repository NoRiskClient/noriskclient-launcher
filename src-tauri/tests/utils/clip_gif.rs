use std::path::{Path, PathBuf};

use image::Rgba;
use noriskclient_launcher_v3_lib::error::CommandError;
use noriskclient_launcher_v3_lib::utils::clip_gif::*;
use noriskclient_launcher_v3_lib::utils::clip_media::{found, import, MediaKind};

const CLEAR: [u8; 4] = [0, 0, 0, 0];
const RED: [u8; 4] = [255, 0, 0, 255];
const GREEN: [u8; 4] = [0, 255, 0, 255];
const BLUE: [u8; 4] = [0, 0, 255, 255];
const PALETTE: [[u8; 3]; 4] = [[9, 9, 9], [255, 0, 0], [0, 255, 0], [0, 0, 255]];

#[derive(Clone, Copy)]
enum After {
    Keep = 1,
    Clear = 2,
    Restore = 3,
}

struct Part<'a> {
    area: (u16, u16, u16, u16),
    pixels: &'a [u8],
    delay: u16,
    after: After,
    palette: Option<[[u8; 3]; 4]>,
}

fn part(area: (u16, u16, u16, u16), pixels: &[u8], delay: u16, after: After) -> Part<'_> {
    Part { area, pixels, delay, after, palette: None }
}

fn gif(size: (u16, u16), parts: &[Part]) -> Vec<u8> {
    let table = |palette: &[[u8; 3]; 4]| {
        let mut bytes = vec![0; 128 * 3];
        bytes[..12].copy_from_slice(palette.as_flattened());
        bytes
    };
    let mut out = b"GIF89a".to_vec();
    out.extend(size.0.to_le_bytes());
    out.extend(size.1.to_le_bytes());
    out.extend([0x86, 1, 0]);
    out.extend(table(&PALETTE));
    for part in parts {
        out.extend([0x21, 0xF9, 4, (part.after as u8) << 2 | 1]);
        out.extend(part.delay.to_le_bytes());
        out.extend([0, 0, 0x2C]);
        for side in [part.area.0, part.area.1, part.area.2, part.area.3] {
            out.extend(side.to_le_bytes());
        }
        out.push(if part.palette.is_some() { 0x86 } else { 0 });
        out.extend(part.palette.iter().flat_map(table));
        out.push(7);
        let mut codes = Vec::new();
        for run in part.pixels.chunks(100) {
            codes.push(0x80);
            codes.extend_from_slice(run);
        }
        codes.push(0x81);
        for block in codes.chunks(255) {
            out.push(block.len() as u8);
            out.extend_from_slice(block);
        }
        out.push(0);
    }
    out.push(0x3B);
    out
}

fn frame(sheet: &Sheet, number: u32) -> Vec<[u8; 4]> {
    let motion = &sheet.motion;
    let (left, top) = (number % motion.columns * motion.width, number / motion.columns * motion.height);
    (0..motion.height)
        .flat_map(|y| (0..motion.width).map(move |x| (x, y)))
        .map(|(x, y)| sheet.picture.get_pixel(left + x, top + y).0)
        .collect()
}

fn problem(bytes: &[u8]) -> (String, Option<Vec<String>>) {
    let error = CommandError::from(unpack(bytes).err().expect("this must be refused"));
    (error.translatable_key.unwrap(), error.args)
}

fn library(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("nrc-clip-gif-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn put(dir: &Path, name: &str, bytes: &[u8]) -> PathBuf {
    std::fs::write(dir.join(name), bytes).unwrap();
    dir.join(name)
}

#[test]
fn every_way_to_clean_up_after_a_picture_is_followed() {
    let whole = (0, 0, 3, 1);
    let sheet = unpack(&gif(
        (3, 1),
        &[
            part(whole, &[1, 1, 1], 5, After::Keep),
            part((1, 0, 1, 1), &[2], 5, After::Restore),
            part((2, 0, 1, 1), &[3], 5, After::Clear),
            part((0, 0, 1, 1), &[0], 5, After::Keep),
            part((0, 0, 2, 1), &[0, 3], 5, After::Keep),
        ],
    ))
    .unwrap();
    assert_eq!(frame(&sheet, 0), [RED, RED, RED]);
    assert_eq!(frame(&sheet, 1), [RED, GREEN, RED]);
    assert_eq!(frame(&sheet, 2), [RED, RED, BLUE], "the green part must be taken back");
    assert_eq!(frame(&sheet, 3), [RED, RED, CLEAR], "the blue part must leave a hole");
    assert_eq!(frame(&sheet, 4), [RED, BLUE, CLEAR]);
}

#[test]
fn a_picture_can_bring_its_own_colours() {
    let mut own = part((0, 0, 2, 1), &[1, 2], 5, After::Keep);
    own.palette = Some([[0, 0, 0], [10, 20, 30], [40, 50, 60], [0, 0, 0]]);
    let sheet = unpack(&gif((2, 1), &[part((0, 0, 2, 1), &[1, 2], 5, After::Keep), own])).unwrap();
    assert_eq!(frame(&sheet, 0), [RED, GREEN]);
    assert_eq!(frame(&sheet, 1), [[10, 20, 30, 255], [40, 50, 60, 255]]);
}

#[test]
fn delays_play_like_in_a_browser() {
    let one = (0, 0, 1, 1);
    let parts: Vec<Part> = [(1, 0), (2, 1), (3, 2), (1, 7), (2, 300)]
        .iter()
        .map(|(colour, delay)| part(one, std::slice::from_ref(colour), *delay, After::Keep))
        .collect();
    assert_eq!(unpack(&gif((1, 1), &parts)).unwrap().motion.delays, [100, 100, 20, 70, 3000]);
}

#[test]
fn a_repeated_picture_is_kept_once_and_shown_longer() {
    let one = (0, 0, 1, 1);
    let parts = [part(one, &[1], 5, After::Keep), part(one, &[1], 0, After::Keep), part(one, &[2], 5, After::Keep)];
    let sheet = unpack(&gif((1, 1), &parts)).unwrap();
    assert_eq!(sheet.motion.delays, [150, 50]);
    assert_eq!(frame(&sheet, 1), [GREEN]);
}

#[test]
fn a_cut_off_gif_keeps_the_part_that_works() {
    let pixels = [1u8; 400];
    let other = [2u8; 400];
    let whole = (0, 0, 20, 20);
    let bytes = gif((20, 20), &[
        part(whole, &pixels, 5, After::Keep),
        part(whole, &other, 5, After::Keep),
        part(whole, &pixels, 5, After::Keep),
    ]);
    let sheet = unpack(&bytes[..bytes.len() - 300]).unwrap();
    assert_eq!(sheet.motion.delays.len(), 2);
    for broken in [&bytes[..9], &bytes[..200], b"GIF89a".as_slice(), &bytes[..450]] {
        assert_eq!(problem(broken).0, "clips.editor.media.not_a_picture");
    }
}

#[test]
fn a_small_file_cannot_unpack_to_something_huge() {
    let dot = [1u8];
    let dots = |size, count: usize| {
        let parts: Vec<Part> = (0..count).map(|_| part((0, 0, 1, 1), &dot, 5, After::Keep)).collect();
        gif(size, &parts)
    };
    assert!(unpack(&dots((4, 4), MAX_FRAMES)).is_ok());
    assert_eq!(problem(&dots((4, 4), MAX_FRAMES + 1)).0, "clips.editor.media.gif_too_long");
    assert_eq!(problem(&dots((2048, 2048), 100)).0, "clips.editor.media.gif_too_long");
    assert_eq!(problem(&dots((1, 1), 0)).0, "clips.editor.media.not_a_picture");
    assert_eq!(problem(&dots((0, 5), 2)).0, "clips.editor.media.not_a_picture");
    assert_eq!(
        problem(&dots((MAX_SIDE as u16 + 1, 1), 2)),
        ("clips.editor.media.too_many_pixels".into(), Some(vec![MAX_SIDE.to_string()]))
    );
    let outside = vec![part((0, 0, 60000, 60000), &dot, 5, After::Keep)];
    assert_eq!(problem(&gif((1, 1), &outside)).0, "clips.editor.media.gif_too_long");
}

#[test]
fn all_pictures_fit_on_one_sheet_and_stay_as_large_as_possible() {
    assert_eq!(cells(2, (320, 200)), (2, (320, 200)));
    assert_eq!(cells(2, (2048, 1024)), (2, (1024, 512)));
    assert_eq!(cells(112, (498, 280)).1, (498, 280));
    for (frames, size) in [(600, (2048, 2048)), (600, (2048, 1)), (150, (640, 360)), (17, (1, 2048)), (1, (1, 1))] {
        let (columns, cell) = cells(frames, size);
        let rows = (frames as u32).div_ceil(columns);
        assert!(columns * cell.0 <= SHEET_SIDE && rows * cell.1 <= SHEET_SIDE, "{frames} {size:?}");
        assert!(cell.0 >= 1 && cell.1 >= 1);
    }
    let (columns, cell) = cells(600, (1000, 1000));
    assert!(cell.0 >= 160, "{columns} {cell:?}");
}

#[test]
fn shrinking_never_tints_the_edge() {
    let pixels: Vec<u8> = (0..1500 * 4).map(|at| if at % 1500 < 751 { 1 } else { 0 }).collect();
    let mut second = pixels.clone();
    second[0] = 2;
    let whole = (0, 0, 1500, 4);
    let bytes = gif((1500, 4), &[part(whole, &pixels, 5, After::Clear), part(whole, &second, 5, After::Clear)]);
    let sheet = unpack(&bytes).unwrap();
    assert_eq!((sheet.motion.width, sheet.motion.height), (1024, 3));
    let shown = frame(&sheet, 0);
    assert!(shown.iter().any(|pixel| pixel[3] > 0 && pixel[3] < 255), "there is no soft edge");
    assert!(shown.iter().filter(|pixel| pixel[3] > 0).all(|pixel| pixel[..3] == RED[..3]));
    assert_eq!(shown[1023], CLEAR);
}

#[test]
fn an_imported_gif_is_found_again_with_its_timing() {
    let dir = library("import");
    let one = (0, 0, 2, 1);
    let moving = gif((2, 1), &[part(one, &[1, 0], 5, After::Clear), part(one, &[0, 2], 9, After::Clear)]);
    let made = import(&dir, &put(&dir, "wave.png", &moving), MediaKind::Picture).unwrap();
    assert_eq!((made.label.as_str(), made.size), ("wave", Some((2, 1))));
    let motion = made.motion.unwrap();
    assert_eq!(motion.delays, [50, 90]);

    let back = found(&dir, &made.file, MediaKind::Picture).unwrap();
    assert_eq!((back.path, back.motion), (made.path.clone(), Some(motion)));
    let picture = image::open(&made.path).unwrap().into_rgba8();
    assert_eq!(picture.pixels().copied().collect::<Vec<_>>(), [RED, CLEAR, CLEAR, GREEN].map(Rgba));
    assert!(found(&dir, &made.file, MediaKind::Song).is_err());

    let still = gif((2, 1), &[part(one, &[1, 0], 5, After::Keep)]);
    let still = import(&dir, &put(&dir, "still.gif", &still), MediaKind::Picture).unwrap();
    assert_eq!(still.motion, None);
    assert_eq!(found(&dir, &still.file, MediaKind::Picture).unwrap().motion, None);
    assert_eq!(image::open(&still.path).unwrap().into_rgba8().into_raw(), [RED, CLEAR].concat());

    std::fs::copy(&still.path, &made.path).unwrap();
    assert!(found(&dir, &made.file, MediaKind::Picture).is_err(), "a sheet without its timing is not usable");
}
