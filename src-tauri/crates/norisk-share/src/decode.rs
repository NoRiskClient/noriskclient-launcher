use openh264::decoder::{DecodedYUV, Decoder as H264Decoder};
use openh264::formats::YUVSource;

use crate::frame::LatestFrame;

pub trait Decoder: Send {
    fn decode(&mut self, annex_b: &[u8], into: &LatestFrame) -> Result<bool, String>;
}

pub struct OpenH264(H264Decoder);

impl OpenH264 {
    pub fn new() -> Result<Self, String> {
        H264Decoder::new().map(Self).map_err(|e| e.to_string())
    }
}

impl Decoder for OpenH264 {
    fn decode(&mut self, annex_b: &[u8], into: &LatestFrame) -> Result<bool, String> {
        match self.0.decode(annex_b).map_err(|e| e.to_string())? {
            Some(yuv) => {
                publish(&yuv, into);
                Ok(true)
            }
            None => Ok(false),
        }
    }
}

fn publish(yuv: &DecodedYUV, into: &LatestFrame) {
    let (width, height) = yuv.dimensions();
    into.publish(width as u32, height as u32, |rgba| yuv.write_rgba8(rgba));
}
