use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{Device, FromSample, Sample, SampleFormat, SampleRate, SizedSample, Stream, StreamConfig, SupportedStreamConfigRange};

use crate::audio::{AudioDevice, AudioError, AudioIo, AudioStarted, CaptureSink, FailureHook, PlaybackSource, SAMPLE_RATE};
use crate::resample::{capture_at, playback_at};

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
    pub on_failure: Option<FailureHook>,
    streams: Vec<Stream>,
}

fn pick<I: Iterator<Item = Device>>(
    wanted: Option<&str>,
    devices: impl FnOnce() -> Option<I>,
    fallback: impl FnOnce() -> Option<Device>,
) -> Option<Device> {
    wanted.and_then(|id| devices()?.find(|d| d.name().is_ok_and(|n| n == id))).or_else(fallback)
}

fn config(device: &Device, input: bool) -> Result<(StreamConfig, SampleFormat), AudioError> {
    let ranges: Vec<_> = if input {
        device.supported_input_configs().map_err(err)?.collect()
    } else {
        device.supported_output_configs().map_err(err)?.collect()
    };
    let range = ranges
        .into_iter()
        .filter(|r| matches!(r.sample_format(), SampleFormat::F32 | SampleFormat::I16 | SampleFormat::I32 | SampleFormat::U16))
        .min_by_key(|r| (closest_rate(r).0.abs_diff(SAMPLE_RATE as u32), r.channels(), r.sample_format() != SampleFormat::F32))
        .ok_or_else(|| AudioError("device offers no usable sample format".into()))?;
    let supported = range.with_sample_rate(closest_rate(&range));
    Ok((supported.config(), supported.sample_format()))
}

fn closest_rate(range: &SupportedStreamConfigRange) -> SampleRate {
    SampleRate(SAMPLE_RATE as u32).clamp(range.min_sample_rate(), range.max_sample_rate())
}

fn err(e: impl std::fmt::Display) -> AudioError {
    AudioError(e.to_string())
}

fn on_error(hook: Option<FailureHook>) -> impl FnMut(cpal::StreamError) + Send + 'static {
    move |e| {
        log::warn!("[Voice] Audio stream error: {e}");
        if let Some(hook) = &hook {
            hook();
        }
    }
}

fn build_input(device: &Device, sink: CaptureSink, hook: Option<FailureHook>) -> Result<Stream, AudioError> {
    let (cfg, format) = config(device, true)?;
    let sink = capture_at(cfg.sample_rate.0, sink);
    match format {
        SampleFormat::I16 => input_stream::<i16>(device, &cfg, sink, hook),
        SampleFormat::I32 => input_stream::<i32>(device, &cfg, sink, hook),
        SampleFormat::U16 => input_stream::<u16>(device, &cfg, sink, hook),
        _ => input_stream::<f32>(device, &cfg, sink, hook),
    }
}

fn input_stream<T: SizedSample>(device: &Device, cfg: &StreamConfig, mut sink: CaptureSink, hook: Option<FailureHook>) -> Result<Stream, AudioError>
where
    f32: FromSample<T>,
{
    let channels = usize::from(cfg.channels.max(1));
    let mut mono: Vec<i16> = Vec::new();
    device
        .build_input_stream(
            cfg,
            move |data: &[T], _: &_| {
                mono.clear();
                mono.extend(data.chunks(channels).map(|frame| {
                    let sum: f32 = frame.iter().map(|&sample| f32::from_sample(sample)).sum();
                    i16::from_sample(sum / channels as f32)
                }));
                sink(&mono);
            },
            on_error(hook),
            None,
        )
        .map_err(err)
}

fn build_output(device: &Device, source: PlaybackSource, hook: Option<FailureHook>) -> Result<Stream, AudioError> {
    let (cfg, format) = config(device, false)?;
    let source = playback_at(cfg.sample_rate.0, source);
    match format {
        SampleFormat::I16 => output_stream::<i16>(device, &cfg, source, hook),
        SampleFormat::I32 => output_stream::<i32>(device, &cfg, source, hook),
        SampleFormat::U16 => output_stream::<u16>(device, &cfg, source, hook),
        _ => output_stream::<f32>(device, &cfg, source, hook),
    }
}

fn output_stream<T: SizedSample + FromSample<i16>>(
    device: &Device,
    cfg: &StreamConfig,
    mut source: PlaybackSource,
    hook: Option<FailureHook>,
) -> Result<Stream, AudioError> {
    let channels = usize::from(cfg.channels.max(1));
    let mut mono = Vec::new();
    device
        .build_output_stream(
            cfg,
            move |data: &mut [T], _: &_| {
                mono.resize(data.len() / channels, 0);
                source(&mut mono);
                for (frame, &sample) in data.chunks_mut(channels).zip(mono.iter()) {
                    frame.fill(T::from_sample(sample));
                }
            },
            on_error(hook),
            None,
        )
        .map_err(err)
}

impl AudioIo for DesktopAudio {
    fn start(&mut self, capture: CaptureSink, playback: PlaybackSource) -> Result<AudioStarted, AudioError> {
        self.stop();
        let host = cpal::default_host();
        let output = pick(self.output.as_deref(), || host.output_devices().ok(), || host.default_output_device())
            .ok_or_else(|| AudioError("no audio output".into()))?;
        let output = build_output(&output, playback, self.on_failure.clone())?;
        output.play().map_err(err)?;
        let input = pick(self.input.as_deref(), || host.input_devices().ok(), || host.default_input_device())
            .ok_or_else(|| AudioError("no microphone".into()))
            .and_then(|device| build_input(&device, capture, self.on_failure.clone()))
            .and_then(|stream| stream.play().map_err(err).map(|()| stream));
        self.streams = vec![output];
        let microphone = match input {
            Ok(stream) => {
                self.streams.push(stream);
                true
            }
            Err(e) => {
                log::warn!("[Voice] Playing without a microphone: {e}");
                false
            }
        };
        Ok(AudioStarted { microphone })
    }

    fn stop(&mut self) {
        self.streams.clear();
    }
}
