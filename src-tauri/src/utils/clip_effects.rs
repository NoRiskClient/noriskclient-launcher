use norisk_ipc::{SpeedSpan, ZoomSpan};

const STRONGEST_ZOOM: f64 = 4.0;
const LONGEST_FADE_SECONDS: f64 = 3.0;
const SLOWEST: f64 = 0.25;
const FASTEST: f64 = 2.0;

pub fn fade(seconds: f64) -> f64 {
    if seconds.is_finite() {
        seconds.clamp(0.0, LONGEST_FADE_SECONDS)
    } else {
        0.0
    }
}

pub fn tidy_zooms(zooms: Vec<ZoomSpan>, duration: Option<f64>) -> Vec<ZoomSpan> {
    let share = |value: f64| if value.is_finite() { value.clamp(0.0, 1.0) } else { 0.5 };
    let zooms = zooms
        .into_iter()
        .filter(|zoom| zoom.factor.is_finite() && zoom.factor > 1.0)
        .map(|zoom| ZoomSpan {
            factor: zoom.factor.min(STRONGEST_ZOOM),
            focus_x: share(zoom.focus_x),
            focus_y: share(zoom.focus_y),
            ..zoom
        })
        .collect();
    in_a_row(zooms, duration, |zoom| (&mut zoom.start_seconds, &mut zoom.end_seconds))
}

pub fn tidy_speeds(speeds: Vec<SpeedSpan>, duration: Option<f64>) -> Vec<SpeedSpan> {
    let speeds = speeds
        .into_iter()
        .filter(|speed| speed.rate.is_finite() && speed.rate > 0.0 && speed.rate != 1.0)
        .map(|speed| SpeedSpan { rate: speed.rate.clamp(SLOWEST, FASTEST), ..speed })
        .collect();
    in_a_row(speeds, duration, |speed| (&mut speed.start_seconds, &mut speed.end_seconds))
}

fn in_a_row<T>(
    spans: Vec<T>,
    duration: Option<f64>,
    edges: impl Fn(&mut T) -> (&mut f64, &mut f64),
) -> Vec<T> {
    let mut spans: Vec<(f64, T)> = spans
        .into_iter()
        .filter_map(|mut span| {
            let (start, end) = edges(&mut span);
            let (start, usable) = (*start, start.is_finite() && end.is_finite());
            usable.then_some((start, span))
        })
        .collect();
    spans.sort_by(|a, b| a.0.total_cmp(&b.0));

    let mut free_from = 0.0f64;
    spans
        .into_iter()
        .filter_map(|(_, mut span)| {
            let (start, end) = edges(&mut span);
            *start = start.max(free_from);
            *end = duration.map_or(*end, |duration| end.min(duration));
            if *end <= *start {
                return None;
            }
            free_from = *end;
            Some(span)
        })
        .collect()
}
