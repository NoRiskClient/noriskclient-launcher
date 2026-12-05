use std::fmt;

use unsafe_libopus::{
    opus_decode, opus_decoder_create, opus_decoder_destroy, opus_encode, opus_encoder_create, opus_encoder_destroy, OpusDecoder, OpusEncoder,
    OPUS_APPLICATION_VOIP,
};

pub const SAMPLE_RATE: i32 = 48_000;
pub const FRAME_SAMPLES: usize = 960;
pub const MAX_PACKET: usize = 1275;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CodecError(pub i32);

impl fmt::Display for CodecError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "opus error {}", self.0)
    }
}

impl std::error::Error for CodecError {}

fn check(code: i32) -> Result<usize, CodecError> {
    usize::try_from(code).map_err(|_| CodecError(code))
}

pub struct Encoder(*mut OpusEncoder);

unsafe impl Send for Encoder {}

impl Encoder {
    pub fn new() -> Result<Self, CodecError> {
        let mut error = 0;
        let state = unsafe { opus_encoder_create(SAMPLE_RATE, 1, OPUS_APPLICATION_VOIP, &mut error) };
        if state.is_null() || error != 0 {
            return Err(CodecError(error));
        }
        Ok(Self(state))
    }

    pub fn encode(&mut self, pcm: &[i16]) -> Result<Vec<u8>, CodecError> {
        if pcm.len() != FRAME_SAMPLES {
            return Err(CodecError(-1));
        }
        let mut out = vec![0u8; MAX_PACKET];
        let len = check(unsafe { opus_encode(self.0, pcm.as_ptr(), FRAME_SAMPLES as i32, out.as_mut_ptr(), MAX_PACKET as i32) })?;
        out.truncate(len);
        Ok(out)
    }
}

impl Drop for Encoder {
    fn drop(&mut self) {
        unsafe { opus_encoder_destroy(self.0) }
    }
}

pub struct Decoder(*mut OpusDecoder);

unsafe impl Send for Decoder {}

impl Decoder {
    pub fn new() -> Result<Self, CodecError> {
        let mut error = 0;
        let state = unsafe { opus_decoder_create(SAMPLE_RATE, 1, &mut error) };
        if state.is_null() || error != 0 {
            return Err(CodecError(error));
        }
        Ok(Self(state))
    }

    pub fn decode(&mut self, packet: Option<&[u8]>) -> Result<Vec<i16>, CodecError> {
        let mut out = vec![0i16; FRAME_SAMPLES];
        let (data, len) = packet.map_or((std::ptr::null(), 0), |p| (p.as_ptr(), p.len() as i32));
        let samples = check(unsafe { opus_decode(self.0, data, len, out.as_mut_ptr(), FRAME_SAMPLES as i32, 0) })?;
        out.truncate(samples);
        Ok(out)
    }
}

impl Drop for Decoder {
    fn drop(&mut self) {
        unsafe { opus_decoder_destroy(self.0) }
    }
}
