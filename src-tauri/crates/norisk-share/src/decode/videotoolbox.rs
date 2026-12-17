use std::ffi::c_void;
use std::ptr;
use std::sync::Mutex;

use super::annexb;
use super::Decoder;
use crate::frame::{Frame, LatestFrame, MAX_HEIGHT, MAX_WIDTH};

type CFTypeRef = *const c_void;
type OSStatus = i32;

#[repr(C)]
#[derive(Clone, Copy)]
struct CMTime {
    value: i64,
    timescale: i32,
    flags: u32,
    epoch: i64,
}

type OutputCallback = extern "C" fn(*mut c_void, *mut c_void, OSStatus, u32, CFTypeRef, CMTime, CMTime);

#[repr(C)]
struct OutputCallbackRecord {
    callback: OutputCallback,
    refcon: *mut c_void,
}

const PIXEL_FORMAT_BGRA: i32 = 0x4247_5241;
const CF_NUMBER_SINT32: isize = 3;
const LOCK_READ_ONLY: u64 = 1;

#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    static kCFAllocatorNull: CFTypeRef;
    static kCFBooleanTrue: CFTypeRef;
    static kCFTypeDictionaryKeyCallBacks: c_void;
    static kCFTypeDictionaryValueCallBacks: c_void;
    fn CFRetain(cf: CFTypeRef) -> CFTypeRef;
    fn CFRelease(cf: CFTypeRef);
    fn CFNumberCreate(allocator: CFTypeRef, kind: isize, value: *const c_void) -> CFTypeRef;
    fn CFDictionaryCreate(
        allocator: CFTypeRef,
        keys: *const CFTypeRef,
        values: *const CFTypeRef,
        count: isize,
        key_callbacks: *const c_void,
        value_callbacks: *const c_void,
    ) -> CFTypeRef;
}

#[link(name = "CoreMedia", kind = "framework")]
extern "C" {
    fn CMVideoFormatDescriptionCreateFromH264ParameterSets(
        allocator: CFTypeRef,
        count: usize,
        pointers: *const *const u8,
        sizes: *const usize,
        nal_header_length: i32,
        out: *mut CFTypeRef,
    ) -> OSStatus;
    fn CMBlockBufferCreateWithMemoryBlock(
        allocator: CFTypeRef,
        memory: *mut c_void,
        block_length: usize,
        block_allocator: CFTypeRef,
        custom_source: *const c_void,
        offset: usize,
        data_length: usize,
        flags: u32,
        out: *mut CFTypeRef,
    ) -> OSStatus;
    fn CMSampleBufferCreateReady(
        allocator: CFTypeRef,
        data: CFTypeRef,
        format: CFTypeRef,
        samples: isize,
        timing_entries: isize,
        timing: *const c_void,
        size_entries: isize,
        sizes: *const usize,
        out: *mut CFTypeRef,
    ) -> OSStatus;
}

#[link(name = "VideoToolbox", kind = "framework")]
extern "C" {
    static kVTVideoDecoderSpecification_EnableHardwareAcceleratedVideoDecoder: CFTypeRef;
    fn VTDecompressionSessionCreate(
        allocator: CFTypeRef,
        format: CFTypeRef,
        decoder_specification: CFTypeRef,
        image_attributes: CFTypeRef,
        callback: *const OutputCallbackRecord,
        out: *mut CFTypeRef,
    ) -> OSStatus;
    fn VTDecompressionSessionDecodeFrame(
        session: CFTypeRef,
        sample: CFTypeRef,
        flags: u32,
        frame_refcon: *mut c_void,
        info_out: *mut u32,
    ) -> OSStatus;
    fn VTDecompressionSessionWaitForAsynchronousFrames(session: CFTypeRef) -> OSStatus;
    fn VTDecompressionSessionInvalidate(session: CFTypeRef);
}

#[link(name = "CoreVideo", kind = "framework")]
extern "C" {
    static kCVPixelBufferPixelFormatTypeKey: CFTypeRef;
    fn CVPixelBufferLockBaseAddress(buffer: CFTypeRef, flags: u64) -> i32;
    fn CVPixelBufferUnlockBaseAddress(buffer: CFTypeRef, flags: u64) -> i32;
    fn CVPixelBufferGetBaseAddress(buffer: CFTypeRef) -> *const u8;
    fn CVPixelBufferGetBytesPerRow(buffer: CFTypeRef) -> usize;
    fn CVPixelBufferGetWidth(buffer: CFTypeRef) -> usize;
    fn CVPixelBufferGetHeight(buffer: CFTypeRef) -> usize;
}

struct Owned(CFTypeRef);

impl Owned {
    fn new(cf: CFTypeRef, what: &str) -> Result<Self, String> {
        if cf.is_null() {
            Err(format!("VideoToolbox: {what} failed"))
        } else {
            Ok(Self(cf))
        }
    }

    fn created(status: OSStatus, cf: CFTypeRef, what: &str) -> Result<Self, String> {
        if status != 0 {
            if !cf.is_null() {
                unsafe { CFRelease(cf) };
            }
            return Err(format!("VideoToolbox: {what} failed ({status})"));
        }
        Self::new(cf, what)
    }
}

impl Drop for Owned {
    fn drop(&mut self) {
        unsafe { CFRelease(self.0) };
    }
}

type Slot = Mutex<Option<Owned>>;

extern "C" fn on_frame(refcon: *mut c_void, _: *mut c_void, status: OSStatus, _: u32, image: CFTypeRef, _: CMTime, _: CMTime) {
    if status != 0 || image.is_null() || refcon.is_null() {
        return;
    }
    let slot = unsafe { &*(refcon as *const Slot) };
    let retained = Owned(unsafe { CFRetain(image) });
    if let Ok(mut latest) = slot.lock() {
        *latest = Some(retained);
    }
}

struct Session {
    session: Owned,
    format: Owned,
    sps: Vec<u8>,
    pps: Vec<u8>,
}

impl Drop for Session {
    fn drop(&mut self) {
        unsafe {
            VTDecompressionSessionWaitForAsynchronousFrames(self.session.0);
            VTDecompressionSessionInvalidate(self.session.0);
        }
    }
}

pub struct VideoToolbox {
    session: Option<Session>,
    decoded: Box<Slot>,
    back: Frame,
}

unsafe impl Send for VideoToolbox {}

impl VideoToolbox {
    pub fn new() -> Result<Self, String> {
        Ok(Self { session: None, decoded: Box::new(Mutex::new(None)), back: Frame::default() })
    }

    fn ensure_session(&mut self, sps: &[u8], pps: &[u8]) -> Result<(), String> {
        if self.session.as_ref().is_some_and(|s| s.sps == sps && s.pps == pps) {
            return Ok(());
        }
        let (width, height) = annexb::sps_dimensions(sps).ok_or("VideoToolbox: unreadable SPS")?;
        if width > MAX_WIDTH || height > MAX_HEIGHT {
            return Err(format!("frame too large: {width}x{height}"));
        }
        self.session = None;
        let refcon = &*self.decoded as *const Slot as *mut c_void;
        self.session = Some(unsafe { create_session(sps, pps, refcon)? });
        Ok(())
    }

    fn decode_slices(&mut self, slices: &[&[u8]]) -> Result<(), String> {
        let Some(session) = self.session.as_ref() else { return Ok(()) };
        let mut avcc = annexb::to_avcc(slices);
        let len = avcc.len();
        unsafe {
            let mut block = ptr::null();
            let status = CMBlockBufferCreateWithMemoryBlock(
                ptr::null(),
                avcc.as_mut_ptr().cast(),
                len,
                kCFAllocatorNull,
                ptr::null(),
                0,
                len,
                0,
                &mut block,
            );
            let block = Owned::created(status, block, "CMBlockBuffer")?;
            let mut sample = ptr::null();
            let status = CMSampleBufferCreateReady(ptr::null(), block.0, session.format.0, 1, 0, ptr::null(), 1, &len, &mut sample);
            let sample = Owned::created(status, sample, "CMSampleBuffer")?;
            let mut info = 0u32;
            let status = VTDecompressionSessionDecodeFrame(session.session.0, sample.0, 0, ptr::null_mut(), &mut info);
            VTDecompressionSessionWaitForAsynchronousFrames(session.session.0);
            if status != 0 {
                return Err(format!("VideoToolbox: decode failed ({status})"));
            }
        }
        Ok(())
    }

    fn publish(&mut self, into: &LatestFrame) -> Result<bool, String> {
        let Some(image) = self.decoded.lock().ok().and_then(|mut slot| slot.take()) else {
            return Ok(false);
        };
        unsafe {
            if CVPixelBufferLockBaseAddress(image.0, LOCK_READ_ONLY) != 0 {
                return Err("VideoToolbox: pixel buffer lock failed".into());
            }
            let width = CVPixelBufferGetWidth(image.0);
            let height = CVPixelBufferGetHeight(image.0);
            let stride = CVPixelBufferGetBytesPerRow(image.0);
            let base = CVPixelBufferGetBaseAddress(image.0);
            let filled = !base.is_null()
                && stride >= width * 4
                && self.back.fill(width as u32, height as u32, |rgba| {
                    let source = std::slice::from_raw_parts(base, stride * height);
                    bgra_to_rgba(source, stride, width, rgba);
                });
            CVPixelBufferUnlockBaseAddress(image.0, LOCK_READ_ONLY);
            if !filled {
                return Err(format!("frame too large: {width}x{height}"));
            }
        }
        into.publish(&mut self.back);
        Ok(true)
    }
}

fn bgra_to_rgba(source: &[u8], stride: usize, width: usize, rgba: &mut [u8]) {
    for (row, out) in source.chunks(stride).zip(rgba.chunks_exact_mut(width * 4)) {
        for (src, dst) in row[..width * 4].chunks_exact(4).zip(out.chunks_exact_mut(4)) {
            dst.copy_from_slice(&[src[2], src[1], src[0], 255]);
        }
    }
}

unsafe fn create_session(sps: &[u8], pps: &[u8], refcon: *mut c_void) -> Result<Session, String> {
    let pointers = [sps.as_ptr(), pps.as_ptr()];
    let sizes = [sps.len(), pps.len()];
    let mut format = ptr::null();
    let status = CMVideoFormatDescriptionCreateFromH264ParameterSets(ptr::null(), 2, pointers.as_ptr(), sizes.as_ptr(), 4, &mut format);
    let format = Owned::created(status, format, "format description")?;

    let spec_keys = [kVTVideoDecoderSpecification_EnableHardwareAcceleratedVideoDecoder];
    let spec_values = [kCFBooleanTrue];
    let spec = Owned::new(dictionary(&spec_keys, &spec_values), "decoder specification")?;

    let pixel_format = Owned::new(CFNumberCreate(ptr::null(), CF_NUMBER_SINT32, (&PIXEL_FORMAT_BGRA as *const i32).cast()), "pixel format")?;
    let attr_keys = [kCVPixelBufferPixelFormatTypeKey];
    let attr_values = [pixel_format.0];
    let attributes = Owned::new(dictionary(&attr_keys, &attr_values), "image attributes")?;

    let record = OutputCallbackRecord { callback: on_frame, refcon };
    let mut session = ptr::null();
    let status = VTDecompressionSessionCreate(ptr::null(), format.0, spec.0, attributes.0, &record, &mut session);
    let session = Owned::created(status, session, "decompression session")?;
    Ok(Session { session, format, sps: sps.to_vec(), pps: pps.to_vec() })
}

unsafe fn dictionary(keys: &[CFTypeRef], values: &[CFTypeRef]) -> CFTypeRef {
    CFDictionaryCreate(
        ptr::null(),
        keys.as_ptr(),
        values.as_ptr(),
        keys.len() as isize,
        &kCFTypeDictionaryKeyCallBacks,
        &kCFTypeDictionaryValueCallBacks,
    )
}

impl Decoder for VideoToolbox {
    fn decode(&mut self, annex_b: &[u8], into: &LatestFrame) -> Result<bool, String> {
        let access = annexb::split(annex_b);
        if let (Some(sps), Some(pps)) = (access.sps, access.pps) {
            self.ensure_session(sps, pps)?;
        }
        if access.slices.is_empty() {
            return Ok(false);
        }
        self.decode_slices(&access.slices)?;
        self.publish(into)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn swizzles_bgra_rows_with_padding() {
        let source = [1, 2, 3, 0, 9, 9, 4, 5, 6, 0, 9, 9];
        let mut rgba = [0u8; 8];
        bgra_to_rgba(&source, 6, 1, &mut rgba);
        assert_eq!(rgba, [3, 2, 1, 255, 6, 5, 4, 255]);
    }

    #[test]
    fn parameter_sets_without_slices_produce_no_frame() {
        let mut decoder = VideoToolbox::new().unwrap();
        let latest = LatestFrame::default();
        assert_eq!(decoder.decode(&[0, 0, 0, 1, 0x09, 0xf0], &latest), Ok(false));
    }
}
