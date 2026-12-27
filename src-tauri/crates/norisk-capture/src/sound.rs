use anyhow::{bail, Context, Result};

use crate::audio::decoder::AudioDecoder;
use crate::audio::encoder::{AudioEncoder, DEFAULT_BITRATE, OUTPUT_CHANNELS, OUTPUT_SAMPLE_RATE};
use crate::av::TIME_BASE_DEN;
use crate::fade::Fades;
use crate::join::{needs_both, Join, Side};
use crate::pace::Pace;
use crate::stretch::stretched;
use crate::trim::{silence, AudioSource};
use crate::writer::AudioTrack;

const CHANNELS: usize = OUTPUT_CHANNELS as usize;
const PREROLL_TICKS: i64 = TIME_BASE_DEN as i64 / 10;
const ENCODER_FRAME: usize = 1024;
const RESYNC_SAMPLES: i64 = 480;
const SEAM: usize = 96;

pub fn samples_at(ticks: i64) -> i64 {
    (i128::from(ticks) * i128::from(OUTPUT_SAMPLE_RATE)).div_euclid(i128::from(TIME_BASE_DEN)) as i64
}

fn ticks_of(samples: i64) -> i64 {
    samples * i64::from(TIME_BASE_DEN) / i64::from(OUTPUT_SAMPLE_RATE)
}

fn hushed_at(request: &norisk_ipc::ExportVerticalRequest, stream: u32, origin: i64, at: i64) -> bool {
    let ticks = |seconds| norisk_ipc::ticks_at(origin, seconds, i64::from(TIME_BASE_DEN));
    request.muted.iter().any(|cut| {
        cut.stream == stream
            && cut.start_seconds.is_finite()
            && cut.end_seconds.is_finite()
            && (ticks(cut.start_seconds)..ticks(cut.end_seconds)).contains(&at)
    })
}

pub struct Voice {
    pub samples: Vec<f32>,
    pub first: i64,
}

impl Voice {
    pub fn frame(&self, at: i64) -> [f32; CHANNELS] {
        let index = at - self.first;
        if index < 0 {
            return [0.0; CHANNELS];
        }
        let index = index as usize * CHANNELS;
        self.samples
            .get(index..index + CHANNELS)
            .map_or([0.0; CHANNELS], |frame| [frame[0], frame[1]])
    }

    fn hush(&mut self, from: i64, to: i64) {
        let at = |sample: i64| (sample - self.first).max(0) as usize;
        let (from, to) = (at(from), at(to));
        silence(&mut self.samples, CHANNELS, from, to);
    }
}

pub fn rebuild(
    sources: &[AudioSource],
    request: &norisk_ipc::ExportVerticalRequest,
    origin: i64,
    span: (i64, i64),
    pace: &Pace,
    fades: &Fades,
    joins: &[Join],
    music: Option<Vec<f32>>,
) -> Result<Vec<AudioTrack>> {
    let start = span.0;
    let length = length_of(span, pace);
    let mut mixed = vec![0f32; length * CHANNELS];
    let mut heard = false;

    for (stream, gain) in chosen(sources.len() as u32, request) {
        let source = &sources[stream as usize];
        heard |= play(&mut mixed, source, (stream, gain), request, origin, span, (pace, joins))?;
    }
    if let Some(bed) = music.filter(|bed| !bed.is_empty()) {
        heard = true;
        add(&mut mixed, &bed);
        crate::music::limit(&mut mixed);
    }
    if !heard {
        log::info!("Every track was turned all the way down or cut away; the clip gets no sound");
        return Ok(Vec::new());
    }

    fade(&mut mixed, fades);
    Ok(vec![encoded(mixed, start, crate::audio::MIX_LABEL)?])
}

pub fn separate(
    sources: &[AudioSource],
    request: &norisk_ipc::ExportVerticalRequest,
    origin: i64,
    span: (i64, i64),
    pace: &Pace,
    fades: &Fades,
    joins: &[Join],
    music: Option<Vec<f32>>,
) -> Result<Vec<AudioTrack>> {
    let Some(recorded) = sources.first() else {
        return Ok(Vec::new());
    };
    let start = span.0;
    let length = length_of(span, pace);
    let touched = norisk_ipc::levels_change_anything(&request.levels)
        || !request.muted.is_empty()
        || recorded.packets.is_empty();

    let mut mixed = vec![0f32; length * CHANNELS];
    let mut heard = !touched && play(&mut mixed, recorded, (0, 1.0), request, origin, span, (pace, joins))?;
    let mut apart = Vec::new();
    for stream in 1..sources.len() as u32 {
        let gain = crate::trim::gain_of(&request.levels, stream);
        if gain <= 0.0 {
            continue;
        }
        let source = &sources[stream as usize];
        let mut own = vec![0f32; length * CHANNELS];
        if !play(&mut own, source, (stream, gain), request, origin, span, (pace, joins))? {
            continue;
        }
        if touched {
            heard = true;
            add(&mut mixed, &own);
        }
        fade(&mut own, fades);
        apart.push(encoded(own, start, &name_of(source, stream))?);
    }
    if let Some(mut bed) = music.filter(|bed| !bed.is_empty()) {
        heard = true;
        bed.resize(length * CHANNELS, 0.0);
        add(&mut mixed, &bed);
        crate::music::limit(&mut mixed);
        fade(&mut bed, fades);
        apart.push(encoded(bed, start, crate::audio::MUSIC_LABEL)?);
    }
    if !heard {
        log::info!("Every track was turned all the way down or cut away; the clip gets no sound");
        return Ok(Vec::new());
    }

    fade(&mut mixed, fades);
    log::info!("Keeping {} track(s) beside the mix", apart.len());
    let mut tracks = vec![encoded(mixed, start, crate::audio::MIX_LABEL)?];
    tracks.append(&mut apart);
    Ok(tracks)
}

fn length_of((start, end): (i64, i64), pace: &Pace) -> usize {
    samples_at(pace.squeeze(end) - start).max(0) as usize
}

fn play(
    into: &mut [f32],
    source: &AudioSource,
    (stream, gain): (u32, f32),
    request: &norisk_ipc::ExportVerticalRequest,
    origin: i64,
    (start, end): (i64, i64),
    (pace, joins): (&Pace, &[Join]),
) -> Result<bool> {
    let Some(voice) = listen(source, stream, request, origin, (start, end))? else {
        return Ok(false);
    };
    let length = into.len() / CHANNELS;
    for piece in pace.pieces(start, end) {
        let reach = |at: i64, side: Side| {
            joins
                .iter()
                .filter(|join| needs_both(join.kind) && !hushed_at(request, stream, origin, join.edge(side)))
                .find(|join| if side == Side::Before { join.from == at } else { join.to == at })
                .map_or(0, |join| samples_at(join.half).max(0) as usize)
        };
        let place = samples_at(pace.squeeze(piece.from) - start).max(0) as usize;
        let until = (samples_at(pace.squeeze(piece.to) - start).max(0) as usize).min(length);
        let sooner = reach(piece.from, Side::After).min(place);
        let (place, until) = (place - sooner, (until + reach(piece.to, Side::Before)).min(length));
        let from = samples_at(piece.from - start) - (sooner as f64 * piece.rate).round() as i64;
        let near: Vec<(&Join, Side)> = joins
            .iter()
            .map(|join| (join, if piece.to <= join.from { Side::Before } else { Side::After }))
            .collect();
        let loud = |step: usize| {
            let shown = start + ticks_of((place + step) as i64);
            near.iter()
                .filter(|(join, _)| (shown - join.shown).abs() <= join.half)
                .map(|(join, side)| join.loudness(*side, shown))
                .product::<f32>()
        };
        let eased = |step: usize, frame: [f32; CHANNELS]| {
            let loud = loud(step);
            frame.map(|sample| sample * loud)
        };
        if piece.rate == 1.0 {
            lay(into, place, until, gain, |step| eased(step, voice.frame(from + step as i64)));
        } else {
            let made = stretched(&voice, from, piece.rate, until.saturating_sub(place) + SEAM);
            lay(into, place, until, gain, |step| {
                eased(step, [made[step * CHANNELS], made[step * CHANNELS + 1]])
            });
        }
    }
    Ok(true)
}

fn add(into: &mut [f32], samples: &[f32]) {
    for (into, sample) in into.iter_mut().zip(samples) {
        *into += sample;
    }
}

fn fade(samples: &mut [f32], fades: &Fades) {
    for (index, frame) in samples.chunks_exact_mut(CHANNELS).enumerate() {
        let level = fades.level(index as f64 / f64::from(OUTPUT_SAMPLE_RATE));
        for sample in frame {
            *sample *= level;
        }
    }
}

fn name_of(source: &AudioSource, stream: u32) -> String {
    match source.format.label.trim() {
        "" | crate::audio::MIX_LABEL => format!("Audio {stream}"),
        named => named.to_string(),
    }
}

fn chosen(tracks: u32, request: &norisk_ipc::ExportVerticalRequest) -> Vec<(u32, f32)> {
    if tracks == 0 {
        return Vec::new();
    }
    let touched = norisk_ipc::levels_change_anything(&request.levels) || !request.muted.is_empty();
    let streams = if tracks > 1 && touched { 1..tracks } else { 0..1 };
    streams
        .map(|stream| (stream, crate::trim::gain_of(&request.levels, stream)))
        .filter(|(_, gain)| *gain > 0.0)
        .collect()
}

fn listen(
    source: &AudioSource,
    stream: u32,
    request: &norisk_ipc::ExportVerticalRequest,
    origin: i64,
    (start, end): (i64, i64),
) -> Result<Option<Voice>> {
    let second = i64::from(TIME_BASE_DEN);
    let level = request.levels.iter().find(|level| level.stream == stream);
    let shift = level.map_or(0, |level| level.offset_ticks(second));
    let (from, to) = level.map_or((None, None), |level| level.window_ticks(second, origin));
    let from = from.map_or(start, |from| from.max(start));
    let to = to.map_or(end, |to| to.min(end));
    if to <= from {
        return Ok(None);
    }

    let wanted: Vec<_> = source
        .packets
        .iter()
        .filter(|packet| {
            let at = packet.pts.saturating_add(shift);
            at >= from - PREROLL_TICKS && at < to
        })
        .collect();
    let Some(first) = wanted.first() else {
        return Ok(None);
    };
    let format = &source.format;
    let mut decoder = AudioDecoder::open(format.sample_rate, format.channels, &format.extradata)
        .context("could not open a decoder for one of the clip's audio tracks")?;
    let mut voice = Voice {
        samples: Vec::new(),
        first: samples_at(first.pts + shift - start),
    };
    for packet in wanted {
        let made = decoder.push(packet)?;
        let at = samples_at(packet.pts + shift - start) - voice.first;
        let filled = (voice.samples.len() / CHANNELS) as i64;
        if (at - filled).abs() > RESYNC_SAMPLES {
            voice.samples.resize(at.max(0) as usize * CHANNELS, 0.0);
        }
        voice.samples.extend(made);
    }
    voice.samples.extend(decoder.finish()?);

    voice.hush(voice.first, samples_at(from - start));
    voice.hush(samples_at(to - start), i64::MAX / 2);
    for cut in request.muted.iter().filter(|cut| cut.stream == stream) {
        if cut.start_seconds.is_finite() && cut.end_seconds.is_finite() {
            let at = |seconds| samples_at(norisk_ipc::ticks_at(origin, seconds, second) - start);
            voice.hush(at(cut.start_seconds), at(cut.end_seconds));
        }
    }
    Ok(Some(voice))
}

pub fn lay(
    mixed: &mut [f32],
    place: usize,
    until: usize,
    gain: f32,
    mut sample: impl FnMut(usize) -> [f32; CHANNELS],
) {
    if until <= place {
        return;
    }
    let steps = until - place;
    let room = mixed.len() / CHANNELS - place;
    let rise = |along: usize| ((along + 1) as f32 / (SEAM + 1) as f32).min(1.0);
    for step in 0..(steps + SEAM).min(room) {
        let ease = rise(step) - if step >= steps { rise(step - steps) } else { 0.0 };
        let frame = sample(step);
        let at = (place + step) * CHANNELS;
        for (into, value) in mixed[at..at + CHANNELS].iter_mut().zip(frame) {
            *into += value * gain * ease;
        }
    }
}

fn encoded(mut samples: Vec<f32>, start: i64, label: &str) -> Result<AudioTrack> {
    for sample in &mut samples {
        *sample = sample.clamp(-1.0, 1.0);
    }
    let whole = ENCODER_FRAME * CHANNELS;
    samples.resize(samples.len().div_ceil(whole).max(1) * whole, 0.0);

    let format = crate::audio::AudioFormat {
        sample_rate: OUTPUT_SAMPLE_RATE as u32,
        channels: OUTPUT_CHANNELS as u16,
    };
    let mut encoder = AudioEncoder::open(format, DEFAULT_BITRATE)
        .context("could not open an encoder for the rebuilt sound")?;
    let start_100ns = (i128::from(start) * 10_000_000 / i128::from(TIME_BASE_DEN)) as i64;
    let mut packets = encoder.push(&samples, start_100ns)?;
    packets.extend(encoder.finish()?);
    let extradata = encoder.extradata();
    if packets.is_empty() || extradata.is_empty() {
        bail!("the rebuilt sound could not be encoded");
    }
    Ok(AudioTrack {
        sample_rate: OUTPUT_SAMPLE_RATE as u32,
        channels: OUTPUT_CHANNELS as u32,
        extradata,
        packets,
        label: label.to_string(),
    })
}
