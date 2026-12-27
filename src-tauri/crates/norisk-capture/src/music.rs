use anyhow::{Context, Result};
use norisk_ipc::MusicTrack;

use crate::audio::encoder::{OUTPUT_CHANNELS, OUTPUT_SAMPLE_RATE};
use crate::audio::file::decode_stretch;
use crate::av::TIME_BASE_DEN;
use crate::trim::{decoded_audio, encode_mix, AudioSource};
use crate::writer::AudioTrack;

pub const CEILING: f32 = 0.89;
const BLOCK_FRAMES: usize = 960;
const REACH_BLOCKS: usize = 5;
const CHANNELS: usize = OUTPUT_CHANNELS as usize;

#[derive(Debug)]
pub struct MediaFault;

impl std::fmt::Display for MediaFault {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("a music or sticker file could not be read")
    }
}

impl std::error::Error for MediaFault {}

pub fn bed(music: &MusicTrack, seconds: f64) -> Result<Vec<f32>> {
    let mut samples = decode_stretch(&music.path, music.starts_at(), seconds).context(MediaFault)?;
    let gain = music.gain();
    for sample in &mut samples {
        *sample *= gain;
    }
    fade_out(&mut samples, (music.fade() * f64::from(OUTPUT_SAMPLE_RATE)) as usize);
    Ok(samples)
}

pub fn fade_out(samples: &mut [f32], frames: usize) {
    let total = samples.len() / CHANNELS;
    let frames = frames.min(total);
    for (index, frame) in samples.chunks_exact_mut(CHANNELS).skip(total - frames).enumerate() {
        let keep = 1.0 - (index + 1) as f32 / frames as f32;
        for sample in frame {
            *sample *= keep;
        }
    }
}

pub fn under(
    audio: &[AudioSource],
    levels: &[norisk_ipc::TrackLevel],
    mut bed: Vec<f32>,
    origin: i64,
) -> Result<Vec<AudioTrack>> {
    if let Some((start, clip)) = decoded_audio(audio, levels)? {
        let frames = |ticks: i64| (ticks as i128 * OUTPUT_SAMPLE_RATE as i128 / TIME_BASE_DEN as i128) as usize;
        let offset = frames((start - origin).max(0)) * CHANNELS;
        let late = (frames((origin - start).max(0)) * CHANNELS).min(clip.len());
        let clip = &clip[late..];
        if bed.len() < offset + clip.len() {
            bed.resize(offset + clip.len(), 0.0);
        }
        for (into, sample) in bed[offset..].iter_mut().zip(clip) {
            *into += sample;
        }
    }
    if bed.is_empty() {
        log::info!("The song is over before the clip starts and there is no other sound");
        return Ok(Vec::new());
    }
    limit(&mut bed);
    Ok(vec![encode_mix(origin, &bed)?])
}

pub fn limit(samples: &mut [f32]) {
    let block = BLOCK_FRAMES * CHANNELS;
    let wanted: Vec<f32> = samples
        .chunks(block)
        .map(|chunk| {
            let peak = chunk.iter().fold(0f32, |peak, sample| peak.max(sample.abs()));
            if peak > CEILING { CEILING / peak } else { 1.0 }
        })
        .collect();
    if wanted.iter().all(|gain| *gain >= 1.0) {
        return;
    }

    let around = |values: &[f32], index: usize| {
        let from = index.saturating_sub(REACH_BLOCKS);
        let to = (index + REACH_BLOCKS + 1).min(values.len());
        from..to
    };
    let lowest: Vec<f32> = (0..wanted.len())
        .map(|index| wanted[around(&wanted, index)].iter().copied().fold(1.0, f32::min))
        .collect();
    let smooth: Vec<f32> = (0..lowest.len())
        .map(|index| {
            let near = &lowest[around(&lowest, index)];
            near.iter().sum::<f32>() / near.len() as f32
        })
        .collect();

    let edge = |index: usize| {
        let before = index.checked_sub(1).map_or(1.0, |index| smooth[index]);
        before.min(smooth.get(index).copied().unwrap_or(1.0))
    };
    for (index, chunk) in samples.chunks_mut(block).enumerate() {
        let (from, to) = (edge(index), edge(index + 1));
        for (frame, pair) in chunk.chunks_mut(CHANNELS).enumerate() {
            let gain = from + (to - from) * frame as f32 / BLOCK_FRAMES as f32;
            for sample in pair {
                *sample = (*sample * gain).clamp(-CEILING, CEILING);
            }
        }
    }
}
