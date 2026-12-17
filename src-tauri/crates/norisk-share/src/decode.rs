use openh264::decoder::Decoder as H264Decoder;
use openh264::formats::YUVSource;

use crate::frame::{Frame, LatestFrame};

pub trait Decoder: Send {
    fn decode(&mut self, annex_b: &[u8], into: &LatestFrame) -> Result<bool, String>;
}

pub struct OpenH264 {
    decoder: H264Decoder,
    back: Frame,
}

impl OpenH264 {
    pub fn new() -> Result<Self, String> {
        let decoder = H264Decoder::new().map_err(|e| e.to_string())?;
        Ok(Self { decoder, back: Frame::default() })
    }
}

impl Decoder for OpenH264 {
    fn decode(&mut self, annex_b: &[u8], into: &LatestFrame) -> Result<bool, String> {
        let Some(yuv) = self.decoder.decode(annex_b).map_err(|e| e.to_string())? else {
            return Ok(false);
        };
        let (width, height) = yuv.dimensions();
        if !self.back.fill(width as u32, height as u32, |rgba| yuv.write_rgba8(rgba)) {
            return Err(format!("frame too large: {width}x{height}"));
        }
        into.publish(&mut self.back);
        Ok(true)
    }
}
