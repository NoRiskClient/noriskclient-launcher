const LONGEST_FADE_SECONDS: f64 = 3.0;

pub fn fade(seconds: f64) -> f64 {
    if seconds.is_finite() {
        seconds.clamp(0.0, LONGEST_FADE_SECONDS)
    } else {
        0.0
    }
}
