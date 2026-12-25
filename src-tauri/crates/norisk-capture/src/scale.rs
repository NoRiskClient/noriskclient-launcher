const ONE: u32 = 1 << 14;

struct Taps {
    first: usize,
    weights: Vec<u32>,
}

pub struct Scaler {
    source: (usize, usize),
    target: (usize, usize),
    across: Vec<Taps>,
    pairs: Option<Vec<[u32; 3]>>,
    down: Vec<Taps>,
    rows: Vec<u8>,
}

impl Scaler {
    pub fn new(source: (usize, usize), target: (usize, usize)) -> Self {
        Self::window(source, target, (0.0, 0.0), (source.0 as f64, source.1 as f64))
    }

    pub fn window(
        source: (usize, usize),
        target: (usize, usize),
        corner: (f64, f64),
        size: (f64, f64),
    ) -> Self {
        let across = taps(source.0, target.0, corner.0, size.0);
        Self {
            source,
            target,
            pairs: pairs(&across, source.0),
            across,
            down: taps(source.1, target.1, corner.1, size.1),
            rows: vec![0; target.0 * source.1],
        }
    }

    pub fn run(&mut self, from: &[u8], from_stride: usize, into: &mut [u8], into_stride: usize) {
        let (source_width, source_height) = self.source;
        let (width, height) = self.target;
        if width == 0 || height == 0 || source_width == 0 || source_height == 0 {
            return;
        }

        let top = self.down.iter().map(|taps| taps.first).min().unwrap_or(0);
        let bottom = self.down.iter().map(|taps| taps.first + taps.weights.len()).max().unwrap_or(0);
        for (line, row) in from
            .chunks(from_stride)
            .zip(self.rows.chunks_exact_mut(width))
            .take(bottom)
            .skip(top)
        {
            if let Some(pairs) = &self.pairs {
                for (slot, [first, near, far]) in row.iter_mut().zip(pairs) {
                    let first = *first as usize;
                    let sum = u32::from(line[first]) * near + u32::from(line[first + 1]) * far;
                    *slot = ((sum + ONE / 2) / ONE) as u8;
                }
                continue;
            }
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

fn pairs(taps: &[Taps], source: usize) -> Option<Vec<[u32; 3]>> {
    if source < 2 {
        return None;
    }
    taps.iter()
        .map(|taps| match taps.weights[..] {
            [near] if taps.first + 1 < source => Some([taps.first as u32, near, 0]),
            [far] => Some([taps.first as u32 - 1, 0, far]),
            [near, far] => Some([taps.first as u32, near, far]),
            _ => None,
        })
        .collect()
}

fn taps(source: usize, target: usize, corner: f64, size: f64) -> Vec<Taps> {
    if source == 0 {
        return Vec::new();
    }
    let ratio = size / target.max(1) as f64;
    let reach = ratio.max(1.0);
    (0..target)
        .map(|at| {
            let centre = corner + (at as f64 + 0.5) * ratio - 0.5;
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
            let last = weights.iter().rposition(|weight| *weight > 0).unwrap_or(0);
            weights.truncate(last + 1);
            let empty = weights.iter().take_while(|weight| **weight == 0).count();
            weights.drain(..empty);
            Taps { first: first + empty, weights }
        })
        .collect()
}
