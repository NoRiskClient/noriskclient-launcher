use std::ffi::CString;
use std::path::Path;

use anyhow::{bail, Context, Result};
use ffmpeg_next::ffi as ff;

use crate::av::av_error;

use super::encoder::{OUTPUT_CHANNELS, OUTPUT_SAMPLE_RATE};

const CONTAINERS: &std::ffi::CStr = c"mp3,mov,aac,wav,flac";
const PROTOCOLS: &std::ffi::CStr = c"file";

struct Reader {
    format: *mut ff::AVFormatContext,
    codec: *mut ff::AVCodecContext,
    packet: *mut ff::AVPacket,
    frame: *mut ff::AVFrame,
    resampler: *mut ff::SwrContext,
    shape: (i32, i32, i32),
    stream: i32,
}

pub fn decode_stretch(path: &Path, from_seconds: f64, seconds: f64) -> Result<Vec<f32>> {
    let frames_of = |seconds: f64| (seconds.max(0.0) * f64::from(OUTPUT_SAMPLE_RATE)).round() as usize;
    let channels = OUTPUT_CHANNELS as usize;
    let skip = frames_of(from_seconds) * channels;
    let wanted = frames_of(seconds) * channels;

    let mut reader = Reader::open(path)?;
    let mut kept = Vec::new();
    let mut passed = 0usize;
    let mut heard = false;
    while kept.len() < wanted {
        let Some(samples) = reader.next()? else {
            break;
        };
        heard |= !samples.is_empty();
        let drop = skip.saturating_sub(passed).min(samples.len());
        passed += samples.len();
        kept.extend_from_slice(&samples[drop..]);
    }
    if !heard {
        bail!("{} holds no sound that can be read", path.display());
    }
    kept.truncate(wanted);
    Ok(kept)
}

impl Reader {
    fn open(path: &Path) -> Result<Self> {
        let name = CString::new(path.as_os_str().to_string_lossy().as_bytes())
            .context("the path contains an interior nul")?;
        unsafe {
            let mut reader = Self {
                format: std::ptr::null_mut(),
                codec: std::ptr::null_mut(),
                packet: std::ptr::null_mut(),
                frame: std::ptr::null_mut(),
                resampler: std::ptr::null_mut(),
                shape: (0, 0, 0),
                stream: -1,
            };

            let mut options: *mut ff::AVDictionary = std::ptr::null_mut();
            ff::av_dict_set(&mut options, c"format_whitelist".as_ptr(), CONTAINERS.as_ptr(), 0);
            ff::av_dict_set(&mut options, c"protocol_whitelist".as_ptr(), PROTOCOLS.as_ptr(), 0);
            let rc = ff::avformat_open_input(&mut reader.format, name.as_ptr(), std::ptr::null(), &mut options);
            ff::av_dict_free(&mut options);
            if rc < 0 {
                bail!("could not open {}: {}", path.display(), av_error(rc));
            }
            let rc = ff::avformat_find_stream_info(reader.format, std::ptr::null_mut());
            if rc < 0 {
                bail!("could not read the streams in {}: {}", path.display(), av_error(rc));
            }

            let mut decoder: *const ff::AVCodec = std::ptr::null();
            reader.stream = ff::av_find_best_stream(
                reader.format,
                ff::AVMediaType::AVMEDIA_TYPE_AUDIO,
                -1,
                -1,
                &mut decoder,
                0,
            );
            if reader.stream < 0 || decoder.is_null() {
                bail!("{} has no sound this FFmpeg build can decode", path.display());
            }
            let stream = *(*reader.format).streams.add(reader.stream as usize);

            reader.codec = ff::avcodec_alloc_context3(decoder);
            reader.packet = ff::av_packet_alloc();
            reader.frame = ff::av_frame_alloc();
            if reader.codec.is_null() || reader.packet.is_null() || reader.frame.is_null() {
                bail!("could not allocate a decoder for {}", path.display());
            }
            let rc = ff::avcodec_parameters_to_context(reader.codec, (*stream).codecpar);
            if rc < 0 {
                bail!("could not describe the sound in {}: {}", path.display(), av_error(rc));
            }
            (*reader.codec).pkt_timebase = (*stream).time_base;
            let rc = ff::avcodec_open2(reader.codec, decoder, std::ptr::null_mut());
            if rc < 0 {
                bail!("opening the decoder for {} failed: {}", path.display(), av_error(rc));
            }
            Ok(reader)
        }
    }

    fn next(&mut self) -> Result<Option<Vec<f32>>> {
        unsafe {
            loop {
                let rc = ff::avcodec_receive_frame(self.codec, self.frame);
                if rc >= 0 {
                    let samples = self.convert();
                    ff::av_frame_unref(self.frame);
                    return samples.map(Some);
                }
                if rc == ff::AVERROR_EOF {
                    return Ok(None);
                }
                if rc != ff::AVERROR(ff::EAGAIN) {
                    bail!("decoding the sound failed: {}", av_error(rc));
                }
                self.feed()?;
            }
        }
    }

    unsafe fn feed(&mut self) -> Result<()> {
        loop {
            let rc = ff::av_read_frame(self.format, self.packet);
            if rc < 0 {
                if rc != ff::AVERROR_EOF {
                    log::warn!("The sound file breaks off early: {}", av_error(rc));
                }
                ff::avcodec_send_packet(self.codec, std::ptr::null());
                return Ok(());
            }
            let mine = (*self.packet).stream_index == self.stream;
            let rc = if mine { ff::avcodec_send_packet(self.codec, self.packet) } else { 0 };
            ff::av_packet_unref(self.packet);
            if rc == ff::AVERROR_INVALIDDATA {
                log::debug!("Skipping a damaged packet in the sound file");
                continue;
            }
            if rc < 0 {
                bail!("decoding the sound failed: {}", av_error(rc));
            }
            if mine {
                return Ok(());
            }
        }
    }

    unsafe fn convert(&mut self) -> Result<Vec<f32>> {
        let frame = &*self.frame;
        let shape = (frame.sample_rate, frame.format, frame.ch_layout.nb_channels);
        if self.resampler.is_null() || self.shape != shape {
            let previous = std::mem::replace(&mut self.resampler, std::ptr::null_mut());
            self.resampler = resampler_for(self.frame, previous)?;
            self.shape = shape;
        }

        let room = ff::swr_get_out_samples(self.resampler, frame.nb_samples).max(0) as usize + 256;
        let mut output = vec![0f32; room * OUTPUT_CHANNELS as usize];
        let mut planes = [output.as_mut_ptr() as *mut u8, std::ptr::null_mut()];
        let produced = ff::swr_convert(
            self.resampler,
            planes.as_mut_ptr(),
            room as i32,
            frame.extended_data as *const *const u8,
            frame.nb_samples,
        );
        if produced < 0 {
            bail!("could not convert the sound: {}", av_error(produced));
        }
        output.truncate(produced as usize * OUTPUT_CHANNELS as usize);
        for sample in &mut output {
            if !sample.is_finite() {
                *sample = 0.0;
            }
        }
        Ok(output)
    }
}

unsafe fn resampler_for(frame: *const ff::AVFrame, mut previous: *mut ff::SwrContext) -> Result<*mut ff::SwrContext> {
    let mut layout = std::mem::zeroed::<ff::AVChannelLayout>();
    ff::av_channel_layout_default(&mut layout, OUTPUT_CHANNELS);
    let mut source = std::mem::zeroed::<ff::AVChannelLayout>();
    if (*frame).ch_layout.order == ff::AVChannelOrder::AV_CHANNEL_ORDER_UNSPEC {
        ff::av_channel_layout_default(&mut source, (*frame).ch_layout.nb_channels);
    } else {
        ff::av_channel_layout_copy(&mut source, &(*frame).ch_layout);
    }
    let rc = ff::swr_alloc_set_opts2(
        &mut previous,
        &layout,
        ff::AVSampleFormat::AV_SAMPLE_FMT_FLT,
        OUTPUT_SAMPLE_RATE,
        &source,
        std::mem::transmute::<i32, ff::AVSampleFormat>((*frame).format),
        (*frame).sample_rate,
        0,
        std::ptr::null_mut(),
    );
    ff::av_channel_layout_uninit(&mut source);
    if rc < 0 || previous.is_null() {
        bail!("could not set up the sound converter: {}", av_error(rc));
    }
    let rc = ff::swr_init(previous);
    if rc < 0 {
        ff::swr_free(&mut previous);
        bail!("could not start the sound converter: {}", av_error(rc));
    }
    Ok(previous)
}

impl Drop for Reader {
    fn drop(&mut self) {
        unsafe {
            ff::swr_free(&mut self.resampler);
            ff::av_frame_free(&mut self.frame);
            ff::av_packet_free(&mut self.packet);
            ff::avcodec_free_context(&mut self.codec);
            ff::avformat_close_input(&mut self.format);
        }
    }
}
