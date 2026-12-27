
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

fn preview_dir() -> PathBuf {
    std::env::temp_dir().join("nrc-clip-preview")
}

const STALE_AFTER: std::time::Duration = std::time::Duration::from_secs(30 * 60);

pub fn fresh_preview_dir() -> Result<PathBuf> {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

    let root = preview_dir();
    sweep_stale(&root, STALE_AFTER);
    let request = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = root.join(format!("{}-{request}", std::process::id()));
    std::fs::create_dir_all(&dir).with_context(|| format!("could not create {}", dir.display()))?;
    Ok(dir)
}

pub fn sweep_stale(root: &Path, older_than: std::time::Duration) {
    let Ok(entries) = std::fs::read_dir(root) else {
        return;
    };
    for entry in entries.flatten() {
        let stale = entry
            .metadata()
            .and_then(|meta| meta.modified())
            .ok()
            .and_then(|modified| modified.elapsed().ok())
            .is_some_and(|age| age > older_than);
        if !stale {
            continue;
        }
        let path = entry.path();
        let _ = if path.is_dir() {
            std::fs::remove_dir_all(&path)
        } else {
            std::fs::remove_file(&path)
        };
    }
}

pub fn prepare(source: &Path, waveform_only: bool) -> Result<Vec<norisk_ipc::PreviewTrack>> {
    let clip = crate::trim::read(source)?;
    let dir = if waveform_only { None } else { Some(fresh_preview_dir()?) };

    let stem = source
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "clip".into());

    let mut out = Vec::new();
    for (index, track) in clip.audio.iter().enumerate() {
        let mut samples = crate::audio::decoder::decode_all(
            track.format.sample_rate,
            track.format.channels,
            &track.format.extradata,
            &track.packets,
        )
        .with_context(|| format!("could not decode audio track {index}"))?;
        if let Some(packet) = track.packets.first() {
            start_with_picture(&mut samples, crate::sound::samples_at(packet.pts - clip.first_pts));
        }

        let path = match &dir {
            Some(dir) => {
                let path = dir.join(format!("{stem}-{index}.wav"));
                write_wav(
                    &path,
                    &samples,
                    crate::audio::encoder::OUTPUT_SAMPLE_RATE as u32,
                    crate::audio::encoder::OUTPUT_CHANNELS as u16,
                )
                .with_context(|| format!("could not write {}", path.display()))?;
                path
            }
            None => PathBuf::new(),
        };

        let label = match track.format.label.as_str() {
            "" => crate::audio::MIX_LABEL.to_string(),
            named => named.to_string(),
        };
        out.push(norisk_ipc::PreviewTrack {
            stream: index as u32,
            adjustable: label != crate::audio::MIX_LABEL,
            label,
            path,
            peaks: crate::buffer::peaks::peaks_of(
                &samples,
                crate::audio::encoder::OUTPUT_SAMPLE_RATE as u32,
                crate::audio::encoder::OUTPUT_CHANNELS as usize,
            ),
        });
    }

    log::info!(
        "Prepared {} audio track(s) for the cutter's preview",
        out.len()
    );
    Ok(out)
}

pub fn start_with_picture(samples: &mut Vec<f32>, first: i64) {
    let shift = first.unsigned_abs() as usize * crate::audio::encoder::OUTPUT_CHANNELS as usize;
    if first < 0 {
        samples.drain(..shift.min(samples.len()));
    } else {
        samples.splice(..0, std::iter::repeat_n(0.0, shift));
    }
}

pub fn write_wav(path: &Path, samples: &[f32], sample_rate: u32, channels: u16) -> Result<()> {
    let bytes_per_sample = 2u32;
    let data_len = samples.len() as u32 * bytes_per_sample;
    let byte_rate = sample_rate * channels as u32 * bytes_per_sample;
    let block_align = channels * bytes_per_sample as u16;

    let mut out = Vec::with_capacity(44 + data_len as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data_len).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes()); // PCM header length
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM
    out.extend_from_slice(&channels.to_le_bytes());
    out.extend_from_slice(&sample_rate.to_le_bytes());
    out.extend_from_slice(&byte_rate.to_le_bytes());
    out.extend_from_slice(&block_align.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes()); // bits per sample
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_len.to_le_bytes());

    for sample in samples {
        let clamped = sample.clamp(-1.0, 1.0);
        let value = if clamped < 0.0 {
            (clamped * 32_768.0) as i16
        } else {
            (clamped * 32_767.0) as i16
        };
        out.extend_from_slice(&value.to_le_bytes());
    }

    std::fs::write(path, out)?;
    Ok(())
}
