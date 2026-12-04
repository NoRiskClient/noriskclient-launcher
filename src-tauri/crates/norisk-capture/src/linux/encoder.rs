use std::ffi::CString;
use std::ptr::{null, null_mut};

use anyhow::{bail, Result};
use ffmpeg_next::ffi as ff;
use norisk_ipc::{ClipCodec, EncoderCapability, EncoderPreference};

use crate::av::{av_error, CHROMA_LOCATION, COLOR_PRIMARIES, COLOR_RANGE, COLOR_SPACE, COLOR_TRANSFER};
use crate::buffer::Packet;

pub const TIME_BASE_DEN: i32 = 90_000;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EncoderSettings {
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub bitrate_kbps: u32,
    pub gop_seconds: f32,
    pub codec: ClipCodec,
    pub encoder: EncoderPreference,
}

pub fn codec_name(codec: ClipCodec, encoder: EncoderPreference) -> Option<&'static str> {
    match (encoder, codec) {
        (EncoderPreference::Nvenc, ClipCodec::H264) => Some("h264_nvenc"),
        (EncoderPreference::Nvenc, ClipCodec::H265) => Some("hevc_nvenc"),
        (EncoderPreference::Nvenc, ClipCodec::Av1) => Some("av1_nvenc"),
        (EncoderPreference::Software, ClipCodec::H264) => Some("libx264"),
        (EncoderPreference::Software, ClipCodec::H265) => Some("libx265"),
        (EncoderPreference::Software, ClipCodec::Av1) => Some("libsvtav1"),
        _ => None,
    }
}

pub fn probe() -> Vec<EncoderCapability> {
    let mut found = Vec::new();
    for encoder in [EncoderPreference::Nvenc, EncoderPreference::Software] {
        for codec in ClipCodec::all() {
            let Some(name) = codec_name(codec, encoder) else {
                continue;
            };
            let settings = EncoderSettings {
                width: 640,
                height: 360,
                fps: 30,
                bitrate_kbps: 2_000,
                gop_seconds: 1.0,
                codec,
                encoder,
            };
            let outcome = VideoEncoder::open(settings);
            if let Err(error) = &outcome {
                log::info!("{name} is not usable here: {error:#}");
            }
            found.push(EncoderCapability {
                codec,
                encoder,
                available: outcome.is_ok(),
                hardware: encoder != EncoderPreference::Software,
                detail: outcome.err().map(|e| format!("{e:#}")),
                driver_too_old: false,
            });
        }
    }
    found
}

pub struct VideoEncoder {
    context: *mut ff::AVCodecContext,
    frame: *mut ff::AVFrame,
    packet: *mut ff::AVPacket,
    scaler: *mut ff::SwsContext,
    name: &'static str,
    extradata: Vec<u8>,
}

unsafe impl Send for VideoEncoder {}

impl VideoEncoder {
    pub fn open(settings: EncoderSettings) -> Result<Self> {
        let Some(name) = codec_name(settings.codec, settings.encoder) else {
            bail!("{:?} cannot encode {:?} on Linux", settings.encoder, settings.codec);
        };
        let name_c = CString::new(name)?;
        unsafe {
            let codec = ff::avcodec_find_encoder_by_name(name_c.as_ptr());
            if codec.is_null() {
                bail!("{name} is not part of this FFmpeg build");
            }
            let mut encoder = Self {
                context: ff::avcodec_alloc_context3(codec),
                frame: ff::av_frame_alloc(),
                packet: ff::av_packet_alloc(),
                scaler: null_mut(),
                name,
                extradata: Vec::new(),
            };
            if encoder.context.is_null() || encoder.frame.is_null() || encoder.packet.is_null() {
                bail!("out of memory while setting up {name}");
            }
            let context = encoder.context;
            (*context).width = settings.width as i32;
            (*context).height = settings.height as i32;
            (*context).time_base = ff::AVRational { num: 1, den: TIME_BASE_DEN };
            (*context).framerate = ff::AVRational { num: settings.fps as i32, den: 1 };
            (*context).bit_rate = settings.bitrate_kbps as i64 * 1000;
            if name != "libsvtav1" {
                (*context).rc_max_rate = (*context).bit_rate;
                (*context).rc_buffer_size = (*context).bit_rate as i32;
            }
            (*context).gop_size = ((settings.gop_seconds.max(0.1) * settings.fps as f32).round() as i32).max(1);
            (*context).max_b_frames = 0;
            (*context).flags |= ff::AV_CODEC_FLAG_GLOBAL_HEADER as i32;
            (*context).color_primaries = COLOR_PRIMARIES;
            (*context).color_trc = COLOR_TRANSFER;
            (*context).colorspace = COLOR_SPACE;
            (*context).color_range = COLOR_RANGE;
            (*context).chroma_sample_location = CHROMA_LOCATION;
            (*context).pix_fmt = if name.ends_with("_nvenc") {
                ff::AVPixelFormat::AV_PIX_FMT_NV12
            } else {
                ff::AVPixelFormat::AV_PIX_FMT_YUV420P
            };
            for (key, value) in tuning(name) {
                set_option(context, key, value);
            }
            let rc = ff::avcodec_open2(context, codec, null_mut());
            if rc < 0 {
                bail!("{name} refused to open: {}", av_error(rc));
            }
            if !(*context).extradata.is_null() && (*context).extradata_size > 0 {
                encoder.extradata =
                    std::slice::from_raw_parts((*context).extradata, (*context).extradata_size as usize).to_vec();
            }
            let frame = encoder.frame;
            (*frame).format = (*context).pix_fmt as i32;
            (*frame).width = settings.width as i32;
            (*frame).height = settings.height as i32;
            let rc = ff::av_frame_get_buffer(frame, 0);
            if rc < 0 {
                bail!("could not allocate a frame for {name}: {}", av_error(rc));
            }
            encoder.scaler = ff::sws_getContext(
                settings.width as i32,
                settings.height as i32,
                ff::AVPixelFormat::AV_PIX_FMT_BGRA,
                settings.width as i32,
                settings.height as i32,
                (*context).pix_fmt,
                ff::SwsFlags::SWS_BILINEAR as i32,
                null_mut(),
                null_mut(),
                null(),
            );
            if encoder.scaler.is_null() {
                bail!("could not set up the colour conversion for {name}");
            }
            let table = ff::sws_getCoefficients(ff::SWS_CS_ITU709 as i32);
            ff::sws_setColorspaceDetails(encoder.scaler, table, 1, table, 0, 0, 1 << 16, 1 << 16);
            Ok(encoder)
        }
    }

    pub fn name(&self) -> &'static str {
        self.name
    }

    pub fn extradata(&self) -> &[u8] {
        &self.extradata
    }

    pub fn encode(&mut self, bgra: &[u8], stride: usize, pts: i64) -> Result<Vec<Packet>> {
        unsafe {
            let frame = self.frame;
            let rc = ff::av_frame_make_writable(frame);
            if rc < 0 {
                bail!("the frame could not be reused: {}", av_error(rc));
            }
            let width = (*frame).width as usize;
            let height = (*frame).height as usize;
            if bgra.len() < stride * height || stride < width * 4 {
                bail!("the captured picture is smaller than the encoder expects");
            }
            let src = [bgra.as_ptr(), null(), null(), null()];
            let src_stride = [stride as i32, 0, 0, 0];
            ff::sws_scale(
                self.scaler,
                src.as_ptr(),
                src_stride.as_ptr(),
                0,
                height as i32,
                (*frame).data.as_ptr(),
                (*frame).linesize.as_ptr(),
            );
            (*frame).pts = pts;
            let rc = ff::avcodec_send_frame(self.context, frame);
            if rc < 0 {
                bail!("{} did not take the frame: {}", self.name, av_error(rc));
            }
            self.drain()
        }
    }

    unsafe fn drain(&mut self) -> Result<Vec<Packet>> {
        let mut out = Vec::new();
        loop {
            let rc = ff::avcodec_receive_packet(self.context, self.packet);
            if rc == ff::AVERROR(ff::EAGAIN) || rc == ff::AVERROR_EOF {
                return Ok(out);
            }
            if rc < 0 {
                bail!("{} failed to encode: {}", self.name, av_error(rc));
            }
            let packet = &*self.packet;
            let data = std::slice::from_raw_parts(packet.data, packet.size as usize);
            out.push(Packet {
                data: data.into(),
                pts: packet.pts,
                dts: packet.dts,
                keyframe: packet.flags & ff::AV_PKT_FLAG_KEY != 0,
            });
            ff::av_packet_unref(self.packet);
        }
    }
}

impl Drop for VideoEncoder {
    fn drop(&mut self) {
        unsafe {
            if !self.scaler.is_null() {
                ff::sws_freeContext(self.scaler);
            }
            ff::av_frame_free(&mut self.frame);
            ff::av_packet_free(&mut self.packet);
            ff::avcodec_free_context(&mut self.context);
        }
    }
}

fn tuning(name: &str) -> &'static [(&'static str, &'static str)] {
    match name {
        n if n.ends_with("_nvenc") => &[
            ("preset", "p5"),
            ("tune", "hq"),
            ("rc", "vbr"),
            ("spatial-aq", "1"),
            ("forced-idr", "1"),
        ],
        "libx264" => &[("preset", "veryfast"), ("tune", "zerolatency")],
        "libx265" => &[("preset", "ultrafast"), ("tune", "zerolatency")],
        "libsvtav1" => &[("preset", "10")],
        _ => &[],
    }
}

unsafe fn set_option(context: *mut ff::AVCodecContext, key: &str, value: &str) {
    if (*context).priv_data.is_null() {
        return;
    }
    let (Ok(key_c), Ok(value_c)) = (CString::new(key), CString::new(value)) else {
        return;
    };
    let rc = ff::av_opt_set((*context).priv_data, key_c.as_ptr(), value_c.as_ptr(), 0);
    if rc < 0 {
        log::debug!("ignored {key}={value}: {}", av_error(rc));
    }
}
