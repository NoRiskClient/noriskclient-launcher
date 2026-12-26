use std::ffi::CString;
use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};
use ffmpeg_next::ffi as ff;
use norisk_ipc::{ticks_at, ClipCodec};

use crate::buffer::{Clip, Packet};
use crate::av::av_error;
use crate::av::TIME_BASE_DEN;
use crate::writer::{write_mp4, AudioTrack, TrackInfo, WrittenClip};

#[derive(Debug, Clone)]
pub struct TrimResult {
    pub path: PathBuf,
    pub duration_seconds: f64,
    pub size_bytes: u64,
    pub start_seconds: f64,
    pub end_seconds: f64,
}

pub fn trim(
    source: &Path,
    destination: &Path,
    start_seconds: f64,
    end_seconds: f64,
    video_start_seconds: Option<f64>,
    video_end_seconds: Option<f64>,
    levels: &[norisk_ipc::TrackLevel],
) -> Result<TrimResult> {
    let clip = read(source)?;

    let (start_seconds, end_seconds) =
        usable_range(start_seconds, end_seconds, clip.duration_seconds())?;

    let want_start = ticks_at(clip.first_pts, start_seconds, TIME_BASE_DEN as i64);
    let want_end = ticks_at(clip.first_pts, end_seconds, TIME_BASE_DEN as i64);

    let begin = keyframe_at_or_before(&clip.video, want_start, clip.first_pts);

    let (picture_start, picture_end) = picture_window(
        video_start_seconds,
        video_end_seconds,
        clip.first_pts,
        want_start,
        want_end,
    );

    let video = windowed_video(&clip.video, begin, picture_start, picture_end);

    if video.is_empty() {
        bail!("no frames fall inside {start_seconds:.1}s to {end_seconds:.1}s");
    }

    let audio = windowed_audio(&clip.audio, levels, clip.first_pts, begin, want_end);

    let audio_track = build_audio(&audio, levels)?;
    let end_pts = furthest_pts(&video, &audio_track, want_end);

    let bytes = total_bytes(&video, &audio_track);

    let cut = Clip {
        start_pts: begin,
        end_pts,
        bytes,
        playback_start_pts: want_start.max(begin),
        packets: video,
    };

    let written: WrittenClip = write_mp4(&cut, destination, &clip.track, &audio_track)
        .with_context(|| format!("could not write the trimmed clip to {}", destination.display()))?;

    Ok(TrimResult {
        path: written.path,
        duration_seconds: written.duration_seconds,
        size_bytes: written.size_bytes,
        start_seconds: (want_start.max(begin) - clip.first_pts) as f64 / TIME_BASE_DEN as f64,
        end_seconds: (end_pts - clip.first_pts) as f64 / TIME_BASE_DEN as f64,
    })
}

pub(crate) fn keyframe_index_at_or_before(packets: &[Packet], pts: i64) -> Option<usize> {
    packets.iter().rposition(|p| p.keyframe && p.pts <= pts)
}

pub fn keyframe_at_or_before(packets: &[Packet], pts: i64, fallback: i64) -> i64 {
    keyframe_index_at_or_before(packets, pts)
        .map(|index| packets[index].pts)
        .unwrap_or(fallback)
}

pub fn picture_window(
    start_seconds: Option<f64>,
    end_seconds: Option<f64>,
    origin: i64,
    begin: i64,
    end: i64,
) -> (i64, i64) {
    let at = |seconds: Option<f64>| {
        seconds
            .filter(|s| s.is_finite())
            .map(|s| ticks_at(origin, s, TIME_BASE_DEN as i64).clamp(begin, end))
    };

    let start = at(start_seconds).unwrap_or(begin);
    (start, at(end_seconds).unwrap_or(end).max(start))
}

pub fn windowed_video(packets: &[Packet], floor: i64, start: i64, end: i64) -> Vec<Packet> {
    let from = keyframe_at_or_before(packets, start, floor).max(floor);
    let Some(first) = packets.iter().position(|p| p.pts >= from) else {
        return Vec::new();
    };
    let Some(last) = packets.iter().rposition(|p| p.pts <= end) else {
        return Vec::new();
    };
    if last < first {
        return Vec::new();
    }
    packets[first..=last].to_vec()
}

pub fn furthest_pts(video: &[Packet], audio: &[AudioTrack], fallback: i64) -> i64 {
    video
        .iter()
        .chain(audio.iter().flat_map(|track| track.packets.iter()))
        .map(|p| p.pts)
        .max()
        .unwrap_or(fallback)
}

pub(crate) fn total_bytes(video: &[Packet], audio: &[AudioTrack]) -> u64 {
    video
        .iter()
        .chain(audio.iter().flat_map(|track| track.packets.iter()))
        .map(|p| p.len() as u64)
        .sum()
}

pub fn windowed_audio(
    sources: &[AudioSource],
    levels: &[norisk_ipc::TrackLevel],
    origin: i64,
    begin: i64,
    end: i64,
) -> Vec<AudioSource> {
    sources
        .iter()
        .enumerate()
        .map(|(index, track)| {
            let level = levels.iter().find(|level| level.stream == index as u32);
            let ticks = level
                .map(|level| level.offset_ticks(TIME_BASE_DEN as i64))
                .unwrap_or(0);
            let (from, to) = level
                .map(|level| level.window_ticks(TIME_BASE_DEN as i64, origin))
                .unwrap_or((None, None));

            let first = from.map(|t| t.max(begin)).unwrap_or(begin);
            let last = to.map(|t| t.min(end)).unwrap_or(end);

            AudioSource {
                format: track.format.clone(),
                packets: track
                    .packets
                    .iter()
                    .filter(|p| {
                        p.pts >= first.saturating_sub(ticks)
                            && p.pts <= last.saturating_sub(ticks)
                    })
                    .map(|p| Packet {
                        pts: p.pts.saturating_add(ticks),
                        dts: p.dts.saturating_add(ticks),
                        ..p.clone()
                    })
                    .collect(),
                quiet: Vec::new(),
            }
        })
        .collect()
}

enum Sound<'a> {
    Nothing,
    Recorded(&'a AudioSource),
    Stems(Vec<(u32, &'a AudioSource)>),
}

fn sound_of<'a>(audio: &'a [AudioSource], levels: &[norisk_ipc::TrackLevel]) -> Sound<'a> {
    let Some(mix) = audio.first() else {
        return Sound::Nothing;
    };

    let hushed = audio.iter().any(|source| !source.quiet.is_empty());
    if !norisk_ipc::levels_change_anything(levels) && !hushed {
        return Sound::Recorded(mix);
    }

    let mut stems: Vec<(u32, &AudioSource)> = audio
        .iter()
        .enumerate()
        .skip(1)
        .map(|(index, source)| (index as u32, source))
        .collect();
    if stems.is_empty() {
        if !mix.quiet.is_empty() {
            stems.push((0, mix));
        } else {
            log::info!("This clip was recorded before the tracks were kept apart, so its balance is fixed; copying the mix");
            return Sound::Recorded(mix);
        }
    }

    stems.retain(|(stream, stem)| gain_of(levels, *stream) > 0.0 && !stem.packets.is_empty());
    if stems.is_empty() {
        log::info!("Every track was turned all the way down or cut away; the clip gets no sound");
        return Sound::Nothing;
    }
    Sound::Stems(stems)
}

pub fn build_audio(
    audio: &[AudioSource],
    levels: &[norisk_ipc::TrackLevel],
) -> Result<Vec<AudioTrack>> {
    match sound_of(audio, levels) {
        Sound::Nothing => Ok(Vec::new()),
        Sound::Recorded(mix) => Ok(as_recorded(mix)),
        Sound::Stems(stems) => Ok(vec![remix(&stems, levels)?]),
    }
}

pub fn decoded_audio(
    audio: &[AudioSource],
    levels: &[norisk_ipc::TrackLevel],
) -> Result<Option<(i64, Vec<f32>)>> {
    match sound_of(audio, levels) {
        Sound::Nothing => Ok(None),
        Sound::Recorded(mix) if mix.packets.is_empty() => Ok(None),
        Sound::Recorded(mix) => mix_down(&[(0, mix)], &[]).map(Some),
        Sound::Stems(stems) => mix_down(&stems, levels).map(Some),
    }
}

pub(crate) fn gain_of(levels: &[norisk_ipc::TrackLevel], stream: u32) -> f32 {
    levels
        .iter()
        .find(|level| level.stream == stream)
        .map_or(1.0, |level| level.gain())
}

fn as_recorded(source: &AudioSource) -> Vec<AudioTrack> {
    if source.packets.is_empty() {
        return Vec::new();
    }
    vec![AudioTrack {
        sample_rate: source.format.sample_rate,
        channels: source.format.channels,
        extradata: source.format.extradata.clone(),
        packets: source.packets.clone(),
        label: source.format.label.clone(),
    }]
}

fn remix(stems: &[(u32, &AudioSource)], levels: &[norisk_ipc::TrackLevel]) -> Result<AudioTrack> {
    let (start_pts, mut mixed) = mix_down(stems, levels)?;
    if mixed.is_empty() {
        bail!("every track was silent, so there is nothing to encode");
    }
    for sample in &mut mixed {
        *sample = sample.clamp(-1.0, 1.0);
    }
    log::info!("Rebuilding the mix from {} track(s)", stems.len());
    encode_mix(start_pts, &mixed)
}

fn mix_down(
    stems: &[(u32, &AudioSource)],
    levels: &[norisk_ipc::TrackLevel],
) -> Result<(i64, Vec<f32>)> {
    use crate::audio::decoder::decode_all;
    use crate::audio::encoder::{OUTPUT_CHANNELS, OUTPUT_SAMPLE_RATE};

    let start_pts = stems
        .iter()
        .filter_map(|(_, stem)| stem.packets.first().map(|p| p.pts))
        .min()
        .context("none of the clip's separate tracks has any audio in this range")?;

    let mut mixed: Vec<f32> = Vec::new();

    for &(stream, stem) in stems {
        let gain = gain_of(levels, stream);
        let mut samples = decode_all(
            stem.format.sample_rate,
            stem.format.channels,
            &stem.format.extradata,
            &stem.packets,
        )?;
        let frame_at = |pts: i64| {
            ((pts - stem.packets[0].pts).max(0) as i128 * OUTPUT_SAMPLE_RATE as i128
                / TIME_BASE_DEN as i128) as usize
        };
        for &(from, to) in &stem.quiet {
            silence(&mut samples, OUTPUT_CHANNELS as usize, frame_at(from), frame_at(to));
        }

        let offset = ((stem.packets[0].pts - start_pts).max(0) as i128
            * OUTPUT_SAMPLE_RATE as i128
            / TIME_BASE_DEN as i128) as usize
            * OUTPUT_CHANNELS as usize;

        if mixed.len() < offset + samples.len() {
            mixed.resize(offset + samples.len(), 0.0);
        }
        for (into, sample) in mixed[offset..].iter_mut().zip(&samples) {
            *into += sample * gain;
        }
    }

    Ok((start_pts, mixed))
}

pub fn encode_mix(start_pts: i64, mixed: &[f32]) -> Result<AudioTrack> {
    use crate::audio::encoder::{AudioEncoder, DEFAULT_BITRATE, OUTPUT_CHANNELS, OUTPUT_SAMPLE_RATE};

    let format = crate::audio::AudioFormat {
        sample_rate: OUTPUT_SAMPLE_RATE as u32,
        channels: OUTPUT_CHANNELS as u16,
    };
    let mut encoder = AudioEncoder::open(format, DEFAULT_BITRATE)
        .context("could not open an encoder for the rebuilt mix")?;

    let start_100ns = (start_pts as i128 * 10_000_000 / TIME_BASE_DEN as i128) as i64;
    let mut packets = encoder.push(mixed, start_100ns)?;
    packets.extend(encoder.finish()?);

    if packets.is_empty() {
        bail!("the rebuilt mix produced no packets");
    }

    let extradata = encoder.extradata();
    if extradata.is_empty() {
        bail!("the rebuilt mix has no codec header, so it would not decode");
    }

    log::info!(
        "Rebuilt the mix into {:.1}s of audio",
        mixed.len() as f64 / (OUTPUT_SAMPLE_RATE as f64 * OUTPUT_CHANNELS as f64)
    );

    Ok(AudioTrack {
        sample_rate: OUTPUT_SAMPLE_RATE as u32,
        channels: OUTPUT_CHANNELS as u32,
        extradata,
        packets,
        label: crate::audio::MIX_LABEL.to_string(),
    })
}

const FADE_FRAMES: usize = 240;

pub fn silence(samples: &mut [f32], channels: usize, from: usize, to: usize) {
    let frames = samples.len() / channels.max(1);
    let (from, to) = (from.min(frames), to.min(frames));
    if to <= from {
        return;
    }
    let fade = FADE_FRAMES.min((to - from) / 2);
    for frame in from..to {
        let into = frame - from;
        let left = to - frame - 1;
        let keep = if into < fade {
            1.0 - (into + 1) as f32 / (fade + 1) as f32
        } else if left < fade {
            1.0 - (left + 1) as f32 / (fade + 1) as f32
        } else {
            0.0
        };
        for sample in &mut samples[frame * channels..(frame + 1) * channels] {
            *sample *= keep;
        }
    }
}

const MIN_TRIM_SECONDS: f64 = 0.5;

pub fn usable_range(start: f64, end: f64, duration: f64) -> Result<(f64, f64)> {
    if !start.is_finite() || !end.is_finite() {
        bail!("the trim range has to be two real numbers");
    }

    let start = start.max(0.0);
    let end = end.min(duration);

    if end - start < MIN_TRIM_SECONDS {
        bail!(
            "a trimmed clip has to be at least {MIN_TRIM_SECONDS} seconds long, and \
             {start:.1}s to {end:.1}s is not"
        );
    }
    Ok((start, end))
}

pub struct SourceClip {
    pub track: TrackInfo,
    pub video: Vec<Packet>,
    pub audio: Vec<AudioSource>,
    pub first_pts: i64,
}

pub struct AudioSource {
    pub format: AudioFormat,
    pub packets: Vec<Packet>,
    pub quiet: Vec<(i64, i64)>,
}

#[derive(Clone)]
pub struct AudioFormat {
    pub sample_rate: u32,
    pub channels: u32,
    pub extradata: Vec<u8>,
    pub label: String,
}

impl SourceClip {
    pub fn duration_seconds(&self) -> f64 {
        let Some(last) = self.video.iter().map(|p| p.pts).max() else {
            return 0.0;
        };
        let frame = TIME_BASE_DEN as i64 / self.track.fps.max(1) as i64;
        (last - self.first_pts + frame).max(0) as f64 / TIME_BASE_DEN as f64
    }
}

pub fn read(path: &Path) -> Result<SourceClip> {
    let c_path = CString::new(path.as_os_str().to_string_lossy().as_bytes())
        .context("the clip path contains an interior nul")?;

    unsafe {
        let mut format_ctx: *mut ff::AVFormatContext = std::ptr::null_mut();
        let rc = ff::avformat_open_input(
            &mut format_ctx,
            c_path.as_ptr(),
            std::ptr::null(),
            std::ptr::null_mut(),
        );
        if rc < 0 {
            bail!("could not open {}: {}", path.display(), av_error(rc));
        }
        let _guard = InputGuard(format_ctx);

        let rc = ff::avformat_find_stream_info(format_ctx, std::ptr::null_mut());
        if rc < 0 {
            bail!("could not read the streams in {}: {}", path.display(), av_error(rc));
        }

        let video_index = ff::av_find_best_stream(
            format_ctx,
            ff::AVMediaType::AVMEDIA_TYPE_VIDEO,
            -1,
            -1,
            std::ptr::null_mut(),
            0,
        );
        if video_index < 0 {
            bail!("{} has no video track", path.display());
        }

        let track = video_track(format_ctx, video_index)?;

        let audio_indices: Vec<i32> = (0..(*format_ctx).nb_streams as i32)
            .filter(|i| {
                let stream = *(*format_ctx).streams.add(*i as usize);
                (*(*stream).codecpar).codec_type == ff::AVMediaType::AVMEDIA_TYPE_AUDIO
            })
            .collect();

        let ours = ff::AVRational {
            num: 1,
            den: TIME_BASE_DEN,
        };
        let video_base = (**(*format_ctx).streams.add(video_index as usize)).time_base;

        let mut audio: Vec<AudioSource> = Vec::with_capacity(audio_indices.len());
        let mut audio_bases = Vec::with_capacity(audio_indices.len());
        for index in &audio_indices {
            audio.push(AudioSource {
                format: audio_format(format_ctx, *index)?,
                packets: Vec::new(),
                quiet: Vec::new(),
            });
            audio_bases.push((**(*format_ctx).streams.add(*index as usize)).time_base);
        }

        let packet = ff::av_packet_alloc();
        if packet.is_null() {
            bail!("av_packet_alloc failed");
        }
        let _packet_guard = PacketGuard(packet);

        let mut video = Vec::new();

        loop {
            let rc = ff::av_read_frame(format_ctx, packet);
            if rc == ff::AVERROR_EOF {
                break;
            }
            if rc < 0 {
                bail!("reading {} failed: {}", path.display(), av_error(rc));
            }

            let index = (*packet).stream_index;
            let (target, source_base) = if index == video_index {
                (&mut video, video_base)
            } else if let Some(slot) = audio_indices.iter().position(|i| *i == index) {
                (&mut audio[slot].packets, audio_bases[slot])
            } else {
                ff::av_packet_unref(packet);
                continue;
            };

            let pts = ff::av_rescale_q((*packet).pts, source_base, ours);
            let dts = ff::av_rescale_q((*packet).dts, source_base, ours);
            let data =
                std::slice::from_raw_parts((*packet).data, (*packet).size.max(0) as usize).to_vec();

            target.push(Packet {
                data: data.into(),
                pts,
                dts,
                keyframe: (*packet).flags & ff::AV_PKT_FLAG_KEY != 0,
            });

            ff::av_packet_unref(packet);
        }

        if video.is_empty() {
            bail!("{} holds no video frames", path.display());
        }

        video.sort_by_key(|p: &Packet| p.dts);
        for source in &mut audio {
            source.packets.sort_by_key(|p: &Packet| p.dts);
        }

        let start_time = (**(*format_ctx).streams.add(video_index as usize)).start_time;
        let first_pts = if start_time == ff::AV_NOPTS_VALUE {
            video[0].pts
        } else {
            ff::av_rescale_q(start_time, video_base, ours)
        };

        Ok(SourceClip {
            track,
            video,
            audio,
            first_pts,
        })
    }
}

unsafe fn video_track(format_ctx: *mut ff::AVFormatContext, index: i32) -> Result<TrackInfo> {
    let stream = *(*format_ctx).streams.add(index as usize);
    let par = (*stream).codecpar;

    let codec = match (*par).codec_id {
        ff::AVCodecID::AV_CODEC_ID_H264 => ClipCodec::H264,
        ff::AVCodecID::AV_CODEC_ID_HEVC => ClipCodec::H265,
        ff::AVCodecID::AV_CODEC_ID_AV1 => ClipCodec::Av1,
        other => bail!("this clip is in a codec the trimmer does not know: {other:?}"),
    };

    let rate = if (*stream).avg_frame_rate.num > 0 {
        (*stream).avg_frame_rate
    } else {
        (*stream).r_frame_rate
    };
    let fps = if rate.den > 0 {
        (rate.num as f64 / rate.den as f64).round().max(1.0) as u32
    } else {
        60
    };

    let extradata = if (*par).extradata.is_null() || (*par).extradata_size <= 0 {
        bail!("this clip has no codec header, so a trimmed copy would not decode");
    } else {
        std::slice::from_raw_parts((*par).extradata, (*par).extradata_size as usize).to_vec()
    };

    Ok(TrackInfo {
        width: (*par).width.max(0) as u32,
        height: (*par).height.max(0) as u32,
        fps,
        time_base_den: TIME_BASE_DEN as i64,
        codec,
        extradata,
    })
}

unsafe fn audio_format(format_ctx: *mut ff::AVFormatContext, index: i32) -> Result<AudioFormat> {
    let stream = *(*format_ctx).streams.add(index as usize);
    let par = (*stream).codecpar;

    let extradata = if (*par).extradata.is_null() || (*par).extradata_size <= 0 {
        Vec::new()
    } else {
        std::slice::from_raw_parts((*par).extradata, (*par).extradata_size as usize).to_vec()
    };

    Ok(AudioFormat {
        sample_rate: (*par).sample_rate.max(0) as u32,
        channels: (*par).ch_layout.nb_channels.max(0) as u32,
        extradata,
        label: stream_label(stream),
    })
}

unsafe fn stream_label(stream: *mut ff::AVStream) -> String {
    for key in ["title", "handler_name"] {
        let Ok(key) = CString::new(key) else { continue };
        let entry = ff::av_dict_get((*stream).metadata, key.as_ptr(), std::ptr::null(), 0);
        if entry.is_null() || (*entry).value.is_null() {
            continue;
        }
        let value = std::ffi::CStr::from_ptr((*entry).value).to_string_lossy();
        if !value.is_empty() && !value.contains("Handler") {
            return value.into_owned();
        }
    }
    String::new()
}

struct InputGuard(*mut ff::AVFormatContext);

impl Drop for InputGuard {
    fn drop(&mut self) {
        unsafe { ff::avformat_close_input(&mut self.0) };
    }
}

struct PacketGuard(*mut ff::AVPacket);

impl Drop for PacketGuard {
    fn drop(&mut self) {
        unsafe { ff::av_packet_free(&mut self.0) };
    }
}
