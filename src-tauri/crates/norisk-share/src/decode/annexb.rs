pub const NAL_SPS: u8 = 7;
pub const NAL_PPS: u8 = 8;

pub fn nal_units(annex_b: &[u8]) -> Vec<&[u8]> {
    let mut starts = Vec::new();
    let mut i = 0;
    while i + 3 <= annex_b.len() {
        if annex_b[i] == 0 && annex_b[i + 1] == 0 && annex_b[i + 2] == 1 {
            starts.push((i, i + 3));
            i += 3;
        } else {
            i += 1;
        }
    }
    let mut units = Vec::with_capacity(starts.len());
    for (index, &(_, begin)) in starts.iter().enumerate() {
        let mut end = starts.get(index + 1).map_or(annex_b.len(), |&(next, _)| next);
        while end > begin && annex_b[end - 1] == 0 {
            end -= 1;
        }
        if end > begin {
            units.push(&annex_b[begin..end]);
        }
    }
    units
}

pub fn nal_type(nal: &[u8]) -> u8 {
    nal.first().map_or(0, |b| b & 0x1f)
}

pub fn to_avcc(nals: &[&[u8]]) -> Vec<u8> {
    let mut out = Vec::with_capacity(nals.iter().map(|n| n.len() + 4).sum());
    for nal in nals {
        out.extend_from_slice(&(nal.len() as u32).to_be_bytes());
        out.extend_from_slice(nal);
    }
    out
}

pub struct Access<'a> {
    pub sps: Option<&'a [u8]>,
    pub pps: Option<&'a [u8]>,
    pub slices: Vec<&'a [u8]>,
}

pub fn split(annex_b: &[u8]) -> Access<'_> {
    let mut access = Access { sps: None, pps: None, slices: Vec::new() };
    for nal in nal_units(annex_b) {
        match nal_type(nal) {
            NAL_SPS => access.sps = Some(nal),
            NAL_PPS => access.pps = Some(nal),
            1..=5 => access.slices.push(nal),
            _ => {}
        }
    }
    access
}

struct Bits {
    data: Vec<u8>,
    pos: usize,
}

impl Bits {
    fn new(rbsp: &[u8]) -> Self {
        let mut data = Vec::with_capacity(rbsp.len());
        let mut zeros = 0;
        for &b in rbsp {
            if zeros >= 2 && b == 3 {
                zeros = 0;
                continue;
            }
            zeros = if b == 0 { zeros + 1 } else { 0 };
            data.push(b);
        }
        Self { data, pos: 0 }
    }

    fn bit(&mut self) -> Option<u32> {
        let byte = *self.data.get(self.pos / 8)?;
        let bit = (byte >> (7 - self.pos % 8)) & 1;
        self.pos += 1;
        Some(bit as u32)
    }

    fn bits(&mut self, n: u32) -> Option<u32> {
        (0..n).try_fold(0u32, |acc, _| Some((acc << 1) | self.bit()?))
    }

    fn ue(&mut self) -> Option<u32> {
        let mut zeros = 0;
        while self.bit()? == 0 {
            zeros += 1;
            if zeros > 31 {
                return None;
            }
        }
        Some(((1u64 << zeros) - 1 + self.bits(zeros)? as u64) as u32)
    }

    fn se(&mut self) -> Option<i32> {
        let v = self.ue()? as i64;
        Some(if v % 2 == 1 { ((v + 1) / 2) as i32 } else { (-(v / 2)) as i32 })
    }
}

pub fn sps_dimensions(sps: &[u8]) -> Option<(u32, u32)> {
    let mut r = Bits::new(sps.get(1..)?);
    let profile = r.bits(8)?;
    r.bits(16)?;
    r.ue()?;
    let mut chroma_format = 1;
    let mut separate_planes = 0;
    if matches!(profile, 100 | 110 | 122 | 244 | 44 | 83 | 86 | 118 | 128 | 138 | 139 | 134 | 135) {
        chroma_format = r.ue()?;
        if chroma_format == 3 {
            separate_planes = r.bit()?;
        }
        r.ue()?;
        r.ue()?;
        r.bit()?;
        if r.bit()? == 1 {
            let lists = if chroma_format == 3 { 12 } else { 8 };
            for i in 0..lists {
                if r.bit()? == 1 {
                    let size = if i < 6 { 16 } else { 64 };
                    let (mut last, mut next) = (8i32, 8i32);
                    for _ in 0..size {
                        if next != 0 {
                            next = (last + r.se()? + 256) % 256;
                        }
                        if next != 0 {
                            last = next;
                        }
                    }
                }
            }
        }
    }
    r.ue()?;
    match r.ue()? {
        0 => {
            r.ue()?;
        }
        1 => {
            r.bit()?;
            r.se()?;
            r.se()?;
            for _ in 0..r.ue()? {
                r.se()?;
            }
        }
        _ => {}
    }
    r.ue()?;
    r.bit()?;
    let width_mbs = r.ue()? + 1;
    let height_map_units = r.ue()? + 1;
    let frame_mbs_only = r.bit()?;
    if frame_mbs_only == 0 {
        r.bit()?;
    }
    r.bit()?;
    let (mut left, mut right, mut top, mut bottom) = (0, 0, 0, 0);
    if r.bit()? == 1 {
        left = r.ue()?;
        right = r.ue()?;
        top = r.ue()?;
        bottom = r.ue()?;
    }
    let array_type = if separate_planes == 1 { 0 } else { chroma_format };
    let (crop_x, crop_y) = match array_type {
        0 => (1, 2 - frame_mbs_only),
        1 => (2, 2 * (2 - frame_mbs_only)),
        2 => (2, 2 - frame_mbs_only),
        _ => (1, 2 - frame_mbs_only),
    };
    let width = (width_mbs * 16).checked_sub(crop_x * (left + right))?;
    let height = ((2 - frame_mbs_only) * height_map_units * 16).checked_sub(crop_y * (top + bottom))?;
    (width > 0 && height > 0).then_some((width, height))
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
