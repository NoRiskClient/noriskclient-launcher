use norisk_share::test_api::{nal_type, nal_units, split, sps_dimensions, to_avcc, Bits};

const SPS_1080P: [u8; 10] = [0x67, 0x42, 0xc0, 0x28, 0xd9, 0x00, 0x78, 0x02, 0x27, 0xe5];
const PPS: [u8; 4] = [0x68, 0xcb, 0x83, 0xcb];

fn annex_b() -> Vec<u8> {
    let mut data = vec![0, 0, 0, 1];
    data.extend_from_slice(&SPS_1080P);
    data.extend_from_slice(&[0, 0, 1]);
    data.extend_from_slice(&PPS);
    data.extend_from_slice(&[0, 0, 0, 1, 0x65, 0x88, 0x00, 0x00, 0x03, 0x01, 0x00]);
    data
}

#[test]
fn splits_three_and_four_byte_start_codes() {
    let data = annex_b();
    let units = nal_units(&data);
    assert_eq!(units.len(), 3);
    assert_eq!(units[0], &SPS_1080P);
    assert_eq!(units[1], &PPS);
    assert_eq!(units[2], &[0x65, 0x88, 0x00, 0x00, 0x03, 0x01]);
}

#[test]
fn sorts_parameter_sets_and_slices() {
    let data = annex_b();
    let access = split(&data);
    assert_eq!(access.sps, Some(&SPS_1080P[..]));
    assert_eq!(access.pps, Some(&PPS[..]));
    assert_eq!(access.slices.len(), 1);
    assert_eq!(nal_type(access.slices[0]), 5);
}

#[test]
fn avcc_prefixes_big_endian_lengths() {
    let avcc = to_avcc(&[&[0x65, 1, 2], &[0x41]]);
    assert_eq!(avcc, vec![0, 0, 0, 3, 0x65, 1, 2, 0, 0, 0, 1, 0x41]);
}

#[test]
fn empty_and_garbage_input_yield_nothing() {
    assert!(nal_units(&[]).is_empty());
    assert!(nal_units(&[1, 2, 3, 4]).is_empty());
    assert!(split(&[0, 0, 1]).slices.is_empty());
    assert_eq!(sps_dimensions(&[0x67]), None);
}

#[test]
fn parses_cropped_1080p_baseline_sps() {
    assert_eq!(sps_dimensions(&SPS_1080P), Some((1920, 1080)));
}

#[test]
fn exp_golomb_reads_signed_and_unsigned() {
    let mut r = Bits::new(&[0b1010_0110, 0b1100_0000]);
    assert_eq!(r.ue(), Some(0));
    assert_eq!(r.ue(), Some(1));
    assert_eq!(r.ue(), Some(2));
    assert_eq!(r.se(), Some(-1));
}

#[test]
fn emulation_prevention_bytes_are_removed() {
    let r = Bits::new(&[0, 0, 3, 1, 0, 0, 3]);
    assert_eq!(r.data, vec![0, 0, 1, 0, 0]);
}

#[derive(Default)]
struct SpsBits(Vec<bool>);

impl SpsBits {
    fn fixed(mut self, value: u32, length: u32) -> Self {
        self.0.extend((0..length).rev().map(|bit| value >> bit & 1 == 1));
        self
    }

    fn ue(self, value: u32) -> Self {
        let coded = value + 1;
        let length = 32 - coded.leading_zeros();
        self.fixed(0, length - 1).fixed(coded, length)
    }

    fn baseline(width_mbs: u32, height_mbs: u32, crop: [u32; 4]) -> Vec<u8> {
        let size = Self::default().fixed(0x42c028, 24).ue(0).ue(0).ue(2).ue(1).fixed(0, 1).ue(width_mbs - 1).ue(height_mbs - 1).fixed(0b111, 3);
        crop.into_iter().fold(size, Self::ue).nal()
    }

    fn nal(self) -> Vec<u8> {
        let bytes = self.0.chunks(8).map(|byte| byte.iter().enumerate().fold(0, |acc, (at, bit)| acc | u8::from(*bit) << (7 - at)));
        let mut nal = vec![0x67];
        for byte in bytes {
            if nal.ends_with(&[0, 0]) && byte <= 3 {
                nal.push(3);
            }
            nal.push(byte);
        }
        nal
    }
}

#[test]
fn absurd_sizes_and_crops_are_refused_instead_of_overflowing() {
    const HUGE: u32 = u32::MAX - 1;
    assert_eq!(sps_dimensions(&SpsBits::baseline(120, 68, [0, 0, 0, 4])), Some((1920, 1080)));
    assert_eq!(sps_dimensions(&SpsBits::baseline(HUGE, 68, [0; 4])), None);
    assert_eq!(sps_dimensions(&SpsBits::baseline(120, HUGE, [0; 4])), None);
    assert_eq!(sps_dimensions(&SpsBits::baseline(120, 68, [HUGE, HUGE, 0, 0])), None);
    assert_eq!(sps_dimensions(&SpsBits::baseline(120, 68, [0, 0, HUGE, 0])), None);
    assert_eq!(sps_dimensions(&SpsBits::baseline(120, 68, [960, 0, 0, 0])), None);
    let scaling_list = SpsBits::default().fixed(0x640028, 24).ue(0).ue(1).ue(0).ue(0).fixed(0b011, 3).ue(HUGE - 1);
    assert_eq!(sps_dimensions(&scaling_list.nal()), None);
}
