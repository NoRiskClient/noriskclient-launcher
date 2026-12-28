use std::ptr::{null, null_mut};

use anyhow::{bail, Result};
use ffmpeg_next::ffi as ff;

use crate::av::av_error;

const THUMBNAIL_WIDTH: u32 = 640;

#[derive(Clone)]
pub struct Still {
    pub data: Vec<u8>,
    pub width: u32,
    pub height: u32,
    pub stride: usize,
}

struct Resources {
    context: *mut ff::AVCodecContext,
    frame: *mut ff::AVFrame,
    packet: *mut ff::AVPacket,
    scaler: *mut ff::SwsContext,
}

impl Drop for Resources {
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

pub fn encode_jpeg(still: &Still) -> Result<Vec<u8>> {
    let width = THUMBNAIL_WIDTH.min(still.width) & !1;
    let height = ((still.height as u64 * width as u64 / still.width.max(1) as u64) as u32).max(2) & !1;
    if width == 0 || still.data.len() < still.stride * still.height as usize {
        bail!("there is no usable picture for a thumbnail");
    }
    unsafe {
        let codec = ff::avcodec_find_encoder(ff::AVCodecID::AV_CODEC_ID_MJPEG);
        if codec.is_null() {
            bail!("this FFmpeg build cannot write JPEG");
        }
        let mut res = Resources {
            context: ff::avcodec_alloc_context3(codec),
            frame: ff::av_frame_alloc(),
            packet: ff::av_packet_alloc(),
            scaler: null_mut(),
        };
        if res.context.is_null() || res.frame.is_null() || res.packet.is_null() {
            bail!("out of memory while making a thumbnail");
        }
        let context = res.context;
        (*context).width = width as i32;
        (*context).height = height as i32;
        (*context).time_base = ff::AVRational { num: 1, den: 1 };
        (*context).pix_fmt = ff::AVPixelFormat::AV_PIX_FMT_YUVJ420P;
        (*context).flags |= ff::AV_CODEC_FLAG_QSCALE as i32;
        (*context).global_quality = ff::FF_QP2LAMBDA as i32 * 4;
        let rc = ff::avcodec_open2(context, codec, null_mut());
        if rc < 0 {
            bail!("the JPEG encoder refused to open: {}", av_error(rc));
        }
        let frame = res.frame;
        (*frame).format = ff::AVPixelFormat::AV_PIX_FMT_YUVJ420P as i32;
        (*frame).width = width as i32;
        (*frame).height = height as i32;
        (*frame).quality = (*context).global_quality;
        let rc = ff::av_frame_get_buffer(frame, 0);
        if rc < 0 {
            bail!("could not allocate the thumbnail: {}", av_error(rc));
        }
        let scaler = ff::sws_getContext(
            still.width as i32,
            still.height as i32,
            ff::AVPixelFormat::AV_PIX_FMT_BGRA,
            width as i32,
            height as i32,
            ff::AVPixelFormat::AV_PIX_FMT_YUVJ420P,
            ff::SwsFlags::SWS_AREA as i32,
            null_mut(),
            null_mut(),
            null(),
        );
        if scaler.is_null() {
            bail!("could not scale the thumbnail");
        }
        res.scaler = scaler;
        let src = [still.data.as_ptr(), null(), null(), null()];
        let src_stride = [still.stride as i32, 0, 0, 0];
        ff::sws_scale(
            res.scaler,
            src.as_ptr(),
            src_stride.as_ptr(),
            0,
            still.height as i32,
            (*frame).data.as_ptr(),
            (*frame).linesize.as_ptr(),
        );
        (*frame).pts = 0;
        let rc = ff::avcodec_send_frame(res.context, frame);
        if rc < 0 {
            bail!("the JPEG encoder did not take the picture: {}", av_error(rc));
        }
        ff::avcodec_send_frame(res.context, null());
        let rc = ff::avcodec_receive_packet(res.context, res.packet);
        if rc < 0 {
            bail!("the JPEG encoder produced nothing: {}", av_error(rc));
        }
        let packet = &*res.packet;
        Ok(std::slice::from_raw_parts(packet.data, packet.size as usize).to_vec())
    }
}
