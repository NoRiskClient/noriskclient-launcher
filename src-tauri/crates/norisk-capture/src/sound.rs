use anyhow::{bail, Context, Result};

use crate::audio::decoder::AudioDecoder;
use crate::audio::encoder::{AudioEncoder, DEFAULT_BITRATE, OUTPUT_CHANNELS, OUTPUT_SAMPLE_RATE};
use crate::av::TIME_BASE_DEN;
use crate::render::Gaps;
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

pub fn separate(
    sources: &[AudioSource],
    request: &norisk_ipc::ExportVerticalRequest,
    origin: i64,
    (start, end): (i64, i64),
    gaps: &Gaps,
) -> Result<Vec<AudioTrack>> {
    let Some(recorded) = sources.first() else {
        return Ok(Vec::new());
    };
    let length = samples_at(gaps.squeeze(end) - start).max(0) as usize;
    let touched = norisk_ipc::levels_change_anything(&request.levels)
        || !request.muted.is_empty()
        || recorded.packets.is_empty();
    let play = |stream: u32, gain: f32| -> Result<Option<Vec<f32>>> {
        let source = &sources[stream as usize];
        let Some(voice) = listen(source, stream, request, origin, (start, end))? else {
            return Ok(None);
        };
        let mut own = vec![0f32; length * CHANNELS];
        for (from, to) in gaps.kept(start, end) {
            let place = samples_at(gaps.squeeze(from) - start).max(0) as usize;
            let until = (samples_at(gaps.squeeze(to) - start).max(0) as usize).min(length);
            let first = samples_at(from - start);
            lay(&mut own, place, until, gain, |step| voice.frame(first + step as i64));
        }
        Ok(Some(own))
    };

    let mut mixed = if touched { None } else { play(0, 1.0)? };
    let mut apart = Vec::new();
    for stream in 1..sources.len() as u32 {
        let gain = crate::trim::gain_of(&request.levels, stream);
        if gain <= 0.0 {
            continue;
        }
        let Some(own) = play(stream, gain)? else {
            continue;
        };
        if touched {
            let whole = mixed.get_or_insert_with(|| vec![0f32; own.len()]);
            for (into, sample) in whole.iter_mut().zip(&own) {
                *into += sample;
            }
        }
        apart.push(encoded(own, start, &name_of(&sources[stream as usize], stream))?);
    }
    let Some(mixed) = mixed else {
        log::info!("Every track was turned all the way down or cut away; the clip gets no sound");
        return Ok(Vec::new());
    };

    log::info!("Keeping {} track(s) beside the mix", apart.len());
    let mut tracks = vec![encoded(mixed, start, crate::audio::MIX_LABEL)?];
    tracks.append(&mut apart);
    Ok(tracks)
}

fn name_of(source: &AudioSource, stream: u32) -> String {
    match source.format.label.trim() {
        "" | crate::audio::MIX_LABEL => format!("Audio {stream}"),
        named => named.to_string(),
    }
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
