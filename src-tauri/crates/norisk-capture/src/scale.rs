const ONE: u32 = 1 << 14;

struct Taps {
    first: usize,
    weights: Vec<u32>,
}

pub struct Scaler {
    source: (usize, usize),
    target: (usize, usize),
    across: Vec<Taps>,
    down: Vec<Taps>,
    rows: Vec<u8>,
}

impl Scaler {
    pub fn new(source: (usize, usize), target: (usize, usize)) -> Self {
        Self {
            source,
            target,
            across: taps(source.0, target.0),
            down: taps(source.1, target.1),
            rows: vec![0; target.0 * source.1],
        }
    }

    pub fn run(&mut self, from: &[u8], from_stride: usize, into: &mut [u8], into_stride: usize) {
        let (source_width, source_height) = self.source;
        let (width, height) = self.target;
        if width == 0 || height == 0 || source_width == 0 || source_height == 0 {
            return;
        }

        for (line, row) in from.chunks(from_stride).zip(self.rows.chunks_exact_mut(width)) {
            for (slot, taps) in row.iter_mut().zip(&self.across) {
                let sum: u32 = line[taps.first..]
                    .iter()
                    .zip(&taps.weights)
                    .map(|(value, weight)| u32::from(*value) * weight)
                    .sum();
                *slot = ((sum + ONE / 2) / ONE) as u8;
            }
        }

        let mut sums = vec![0u32; width];
        for (taps, out) in self.down.iter().zip(into.chunks_mut(into_stride)) {
            sums.fill(ONE / 2);
            for (index, weight) in taps.weights.iter().enumerate() {
                let start = (taps.first + index) * width;
                for (sum, value) in sums.iter_mut().zip(&self.rows[start..start + width]) {
                    *sum += u32::from(*value) * weight;
                }
            }
            for (slot, sum) in out.iter_mut().zip(&sums) {
                *slot = (sum / ONE) as u8;
            }
        }
    }
}

fn taps(source: usize, target: usize) -> Vec<Taps> {
    if source == 0 {
        return Vec::new();
    }
    let ratio = source as f64 / target.max(1) as f64;
    let reach = ratio.max(1.0);
    (0..target)
        .map(|at| {
            let centre = (at as f64 + 0.5) * ratio - 0.5;
            let first = (centre - reach).ceil().max(0.0) as usize;
            let last = ((centre + reach).floor().max(0.0) as usize).min(source - 1);
            let first = first.min(last);
            let raw: Vec<f64> = (first..=last)
                .map(|index| (1.0 - (index as f64 - centre).abs() / reach).max(0.0))
                .collect();
            let total: f64 = raw.iter().sum();
            let mut weights: Vec<u32> = if total > 0.0 {
                raw.iter().map(|w| (w / total * f64::from(ONE)).round() as u32).collect()
            } else {
                raw.iter().map(|_| ONE / raw.len() as u32).collect()
            };
            let heaviest = (0..weights.len()).max_by_key(|&index| weights[index]).unwrap_or(0);
            let rest: u32 = weights.iter().sum::<u32>() - weights[heaviest];
            weights[heaviest] = ONE - rest;
            Taps { first, weights }
        })
        .collect()
}
