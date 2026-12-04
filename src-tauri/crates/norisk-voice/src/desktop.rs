use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{Device, SampleFormat, SampleRate, Stream, StreamConfig};

use crate::audio::{AudioDevice, AudioError, AudioIo, CaptureSink, PlaybackSource, SAMPLE_RATE};

pub fn input_devices() -> Vec<AudioDevice> {
    let host = cpal::default_host();
    let default = host.default_input_device().and_then(|d| d.name().ok());
    list(host.input_devices().map(|d| d.collect()).unwrap_or_default(), default)
}

pub fn output_devices() -> Vec<AudioDevice> {
    let host = cpal::default_host();
    let default = host.default_output_device().and_then(|d| d.name().ok());
    list(host.output_devices().map(|d| d.collect()).unwrap_or_default(), default)
}

fn list(devices: Vec<Device>, default: Option<String>) -> Vec<AudioDevice> {
    devices
        .into_iter()
        .filter_map(|d| d.name().ok())
        .map(|name| AudioDevice { is_default: default.as_deref() == Some(name.as_str()), id: name.clone(), name })
        .collect()
}

#[derive(Default)]
pub struct DesktopAudio {
    pub input: Option<String>,
    pub output: Option<String>,
    streams: Vec<Stream>,
}

impl DesktopAudio {
    pub fn new(input: Option<String>, output: Option<String>) -> Self {
        Self { input, output, streams: Vec::new() }
    }
}

fn pick(devices: Option<impl Iterator<Item = Device>>, wanted: Option<&str>, fallback: Option<Device>) -> Option<Device> {
    wanted.and_then(|id| devices?.find(|d| d.name().is_ok_and(|n| n == id))).or(fallback)
}

fn config(device: &Device, input: bool) -> Result<(StreamConfig, SampleFormat), AudioError> {
    let ranges: Vec<_> = if input {
        device.supported_input_configs().map_err(err)?.collect()
    } else {
        device.supported_output_configs().map_err(err)?.collect()
    };
    let rate = SampleRate(SAMPLE_RATE as u32);
    let range = ranges
        .into_iter()
        .filter(|r| r.min_sample_rate() <= rate && r.max_sample_rate() >= rate)
        .filter(|r| matches!(r.sample_format(), SampleFormat::I16 | SampleFormat::F32))
        .min_by_key(|r| (r.channels(), r.sample_format() != SampleFormat::F32))
        .ok_or_else(|| AudioError(format!("device does not support {SAMPLE_RATE} Hz")))?;
    let supported = range.with_sample_rate(rate);
    Ok((supported.config(), supported.sample_format()))
}

fn err(e: impl std::fmt::Display) -> AudioError {
    AudioError(e.to_string())
}

fn on_error(e: cpal::StreamError) {
    log::warn!("[Voice] Audio stream error: {e}");
}

fn to_i16(v: f32) -> i16 {
    (v.clamp(-1.0, 1.0) * i16::MAX as f32) as i16
}

fn build_input(device: &Device, mut sink: CaptureSink) -> Result<Stream, AudioError> {
    let (cfg, format) = config(device, true)?;
    let channels = usize::from(cfg.channels.max(1));
    let mut mono = Vec::new();
    let stream = match format {
        SampleFormat::F32 => device.build_input_stream(
            &cfg,
            move |data: &[f32], _: &_| {
                mono.clear();
                mono.extend(data.chunks(channels).map(|c| to_i16(c.iter().sum::<f32>() / channels as f32)));
                sink(&mono);
            },
            on_error,
            None,
        ),
        _ => device.build_input_stream(
            &cfg,
            move |data: &[i16], _: &_| {
                mono.clear();
                mono.extend(data.chunks(channels).map(|c| (c.iter().map(|&s| i32::from(s)).sum::<i32>() / channels as i32) as i16));
                sink(&mono);
            },
            on_error,
            None,
        ),
    };
    stream.map_err(err)
}

fn build_output(device: &Device, mut source: PlaybackSource) -> Result<Stream, AudioError> {
    let (cfg, format) = config(device, false)?;
    let channels = usize::from(cfg.channels.max(1));
    let mut mono = Vec::new();
    let stream = match format {
        SampleFormat::F32 => device.build_output_stream(
            &cfg,
            move |data: &mut [f32], _: &_| {
                mono.resize(data.len() / channels, 0);
                source(&mut mono);
                for (frame, &s) in data.chunks_mut(channels).zip(mono.iter()) {
                    frame.fill(f32::from(s) / i16::MAX as f32);
                }
            },
            on_error,
            None,
        ),
        _ => device.build_output_stream(
            &cfg,
            move |data: &mut [i16], _: &_| {
                mono.resize(data.len() / channels, 0);
                source(&mut mono);
                for (frame, &s) in data.chunks_mut(channels).zip(mono.iter()) {
                    frame.fill(s);
                }
            },
            on_error,
            None,
        ),
    };
    stream.map_err(err)
}

impl AudioIo for DesktopAudio {
    fn start(&mut self, capture: CaptureSink, playback: PlaybackSource) -> Result<(), AudioError> {
        self.stop();
        let host = cpal::default_host();
        let input = pick(host.input_devices().ok(), self.input.as_deref(), host.default_input_device())
            .ok_or_else(|| AudioError("no microphone".into()))?;
        let output = pick(host.output_devices().ok(), self.output.as_deref(), host.default_output_device())
            .ok_or_else(|| AudioError("no audio output".into()))?;
        let streams = vec![build_input(&input, capture)?, build_output(&output, playback)?];
        for stream in &streams {
            stream.play().map_err(err)?;
        }
        self.streams = streams;
        Ok(())
    }

    fn stop(&mut self) {
        self.streams.clear();
    }
}
