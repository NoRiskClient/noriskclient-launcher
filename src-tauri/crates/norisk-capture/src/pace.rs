use norisk_ipc::{ticks_at, ExportVerticalRequest, SpeedSpan};

use crate::av::TIME_BASE_DEN;
use crate::render::Gaps;

pub const SLOWEST: f64 = 0.25;
pub const FASTEST: f64 = 2.0;

#[derive(Debug, Clone, Copy, PartialEq)]
struct Bend {
    from: i64,
    to: i64,
    rate: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Piece {
    pub from: i64,
    pub to: i64,
    pub rate: f64,
}

pub struct Pace {
    pub gaps: Gaps,
    bends: Vec<Bend>,
}

impl Pace {
    pub fn new(request: &ExportVerticalRequest, origin: i64, start: i64, end: i64) -> Self {
        let gaps = Gaps::new(&request.removed, origin, start, end);
        let bends = bends(&request.speeds, &gaps, origin, start, end);
        Self { gaps, bends }
    }

    pub fn even(&self) -> bool {
        self.bends.is_empty()
    }

    fn stretched(&self, kept: i64) -> i64 {
        let longer: f64 = self
            .bends
            .iter()
            .take_while(|bend| bend.from < kept)
            .map(|bend| (kept.min(bend.to) - bend.from) as f64 * (1.0 / bend.rate - 1.0))
            .sum();
        kept + longer.round() as i64
    }

    pub fn squeeze(&self, pts: i64) -> i64 {
        self.stretched(self.gaps.squeeze(pts))
    }

    pub fn shift(&self, pts: i64) -> Option<i64> {
        self.gaps.shift(pts).map(|kept| self.stretched(kept))
    }

    pub fn rate_at(&self, pts: i64) -> f64 {
        let kept = self.gaps.squeeze(pts);
        self.bends
            .iter()
            .find(|bend| (bend.from..bend.to).contains(&kept))
            .map_or(1.0, |bend| bend.rate)
    }

    pub fn pieces(&self, start: i64, end: i64) -> Vec<Piece> {
        let mut pieces = Vec::new();
        for (from, to) in self.gaps.kept(start, end) {
            let kept_from = self.gaps.squeeze(from);
            let back = from - kept_from;
            let mut at = from;
            for bend in &self.bends {
                let (first, last) = ((bend.from + back).max(at), (bend.to + back).min(to));
                if last <= first {
                    continue;
                }
                if first > at {
                    pieces.push(Piece { from: at, to: first, rate: 1.0 });
                }
                pieces.push(Piece { from: first, to: last, rate: bend.rate });
                at = last;
            }
            if to > at {
                pieces.push(Piece { from: at, to, rate: 1.0 });
            }
        }
        pieces
    }
}

fn bends(speeds: &[SpeedSpan], gaps: &Gaps, origin: i64, start: i64, end: i64) -> Vec<Bend> {
    let at = |seconds: f64| gaps.squeeze(ticks_at(origin, seconds, i64::from(TIME_BASE_DEN)).clamp(start, end.max(start)));
    let mut bends: Vec<Bend> = speeds
        .iter()
        .filter(|speed| speed.start_seconds.is_finite() && speed.end_seconds.is_finite() && speed.rate.is_finite())
        .map(|speed| Bend {
            from: at(speed.start_seconds),
            to: at(speed.end_seconds),
            rate: speed.rate.clamp(SLOWEST, FASTEST),
        })
        .collect();
    bends.sort_by_key(|bend| bend.from);
    let mut free_from = i64::MIN;
    bends.retain_mut(|bend| {
        bend.from = bend.from.max(free_from);
        let used = bend.to > bend.from && bend.rate != 1.0;
        if used {
            free_from = bend.to;
        }
        used
    });
    bends
}

pub fn repeats(shown: i64, until: i64, step: i64) -> impl Iterator<Item = i64> {
    let step = step.max(1);
    (1..).map(move |count| shown + count * step).take_while(move |at| *at < until - step / 2)
}
