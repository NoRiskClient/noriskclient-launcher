use crate::audio::encoder::OUTPUT_CHANNELS;
use crate::sound::Voice;

const CHANNELS: usize = OUTPUT_CHANNELS as usize;
const HOP: usize = 1024;
const SEARCH: i64 = 320;
const COARSE: usize = 4;

pub fn stretched(voice: &Voice, from: i64, rate: f64, length: usize) -> Vec<f32> {
    let window: Vec<f32> = (0..2 * HOP)
        .map(|at| 0.5 - 0.5 * (std::f32::consts::PI * at as f32 / HOP as f32).cos())
        .collect();
    let mut made = vec![0f32; (length + 2 * HOP) * CHANNELS];
    let mut last: Option<i64> = None;

    for grain in 0..length.div_ceil(HOP) + 1 {
        let wanted = from + (grain as f64 * HOP as f64 * rate).round() as i64 - HOP as i64;
        let start = last.map_or(wanted, |last| closest(voice, last + HOP as i64, wanted));
        for (step, weight) in window.iter().enumerate() {
            let into = grain * HOP + step;
            if into >= HOP && into < length + HOP {
                let frame = voice.frame(start + step as i64);
                let at = (into - HOP) * CHANNELS;
                for (sum, value) in made[at..at + CHANNELS].iter_mut().zip(frame) {
                    *sum += value * weight;
                }
            }
        }
        last = Some(start);
    }
    made.truncate(length * CHANNELS);
    made
}

fn closest(voice: &Voice, natural: i64, wanted: i64) -> i64 {
    let mono = |from: i64, count: usize| -> Vec<f32> {
        (0..count as i64).map(|at| voice.frame(from + at).iter().sum()).collect()
    };
    let pattern = mono(natural, HOP);
    let around = mono(wanted - SEARCH, HOP + 2 * SEARCH as usize + 1);
    let alike = |shift: usize, stride: usize| {
        let (mut product, mut energy) = (0f32, 1e-6f32);
        for (left, right) in pattern.iter().step_by(stride).zip(around[shift..].iter().step_by(stride)) {
            product += left * right;
            energy += right * right;
        }
        product / energy.sqrt()
    };
    let best = |shifts: &mut dyn Iterator<Item = usize>, stride: usize, first: usize| {
        let mut best = (first, alike(first, stride));
        for shift in shifts {
            let score = alike(shift, stride);
            if score > best.1 {
                best = (shift, score);
            }
        }
        best.0
    };
    let widest = 2 * SEARCH as usize;
    let rough = best(&mut (0..=widest).step_by(COARSE), COARSE, SEARCH as usize);
    let fine = best(
        &mut (rough.saturating_sub(COARSE)..=(rough + COARSE).min(widest)),
        1,
        rough,
    );
    wanted - SEARCH + fine as i64
}
