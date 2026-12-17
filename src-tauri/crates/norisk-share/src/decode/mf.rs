use std::mem::ManuallyDrop;

use windows::core::{w, Interface, GUID};
use windows::Win32::Foundation::HMODULE;
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_HARDWARE;
use windows::Win32::Graphics::Direct3D11::{D3D11CreateDevice, ID3D11Multithread, D3D11_CREATE_DEVICE_VIDEO_SUPPORT, D3D11_SDK_VERSION};
use windows::Win32::Media::MediaFoundation::{
    IMF2DBuffer, IMFDXGIBuffer, IMFDXGIDeviceManager, IMFMediaType, IMFSample, IMFTransform, MFCreateDXGIDeviceManager, MFCreateMediaType, MFCreateMemoryBuffer, MFCreateSample, MFMediaType_Video, MFShutdown,
    MFStartup, MFVideoArea, MFVideoFormat_H264, MFVideoFormat_NV12, MFSTARTUP_NOSOCKET, MFT_MESSAGE_COMMAND_FLUSH, MFT_MESSAGE_NOTIFY_BEGIN_STREAMING, MFT_MESSAGE_NOTIFY_START_OF_STREAM, MFT_MESSAGE_SET_D3D_MANAGER,
    MFT_OUTPUT_DATA_BUFFER, MFT_OUTPUT_STREAM_PROVIDES_SAMPLES, MF_E_NOTACCEPTING, MF_E_TRANSFORM_NEED_MORE_INPUT, MF_E_TRANSFORM_STREAM_CHANGE, MF_LOW_LATENCY, MF_MT_FRAME_SIZE, MF_MT_MAJOR_TYPE,
    MF_MT_MINIMUM_DISPLAY_APERTURE, MF_MT_SUBTYPE, MF_SA_D3D11_AWARE, MF_VERSION,
};
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED};
use windows::Win32::System::LibraryLoader::LoadLibraryW;

use super::Decoder;
use crate::frame::{Frame, LatestFrame};

const CLSID_MS_H264_DECODER: GUID = GUID::from_u128(0x62ce7e72_4c71_4d20_b15d_452831a87d9d);
const NAL_IDR: u8 = 5;
const NAL_SPS: u8 = 7;

pub struct MfDecoder {
    pipeline: Option<Pipeline>,
    back: Frame,
    waiting_for_keyframe: bool,
}

unsafe impl Send for MfDecoder {}

impl MfDecoder {
    pub fn new() -> Result<Self, String> {
        std::thread::scope(|scope| scope.spawn(|| Runtime::start().and_then(|_runtime| create_decoder().map(drop))).join()).map_err(|_| "media foundation probe panicked".to_owned())??;
        Ok(Self { pipeline: None, back: Frame::default(), waiting_for_keyframe: true })
    }
}

impl Decoder for MfDecoder {
    fn decode(&mut self, annex_b: &[u8], into: &LatestFrame) -> Result<bool, String> {
        if self.waiting_for_keyframe {
            if !starts_a_picture(annex_b) {
                return Err("waiting for a keyframe".into());
            }
            self.waiting_for_keyframe = false;
        }
        let pipeline = match &mut self.pipeline {
            Some(pipeline) => pipeline,
            None => self.pipeline.insert(Pipeline::new()?),
        };
        match pipeline.decode(annex_b, &mut self.back) {
            Ok(produced) => {
                if produced {
                    into.publish(&mut self.back);
                }
                Ok(produced)
            }
            Err(e) => {
                pipeline.flush();
                self.waiting_for_keyframe = true;
                Err(e)
            }
        }
    }
}

fn starts_a_picture(annex_b: &[u8]) -> bool {
    annex_b.windows(4).any(|w| w[..3] == [0, 0, 1] && matches!(w[3] & 0x1f, NAL_IDR | NAL_SPS))
}

pub(crate) struct Runtime;

impl Runtime {
    pub(crate) fn start() -> Result<Self, String> {
        unsafe { LoadLibraryW(w!("mfplat.dll")) }.map_err(|e| format!("media foundation missing: {e}"))?;
        unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.ok().map_err(|e| format!("com init failed: {e}"))?;
        if let Err(e) = unsafe { MFStartup(MF_VERSION, MFSTARTUP_NOSOCKET) } {
            unsafe { CoUninitialize() };
            return Err(format!("media foundation unavailable: {e}"));
        }
        Ok(Self)
    }
}

impl Drop for Runtime {
    fn drop(&mut self) {
        unsafe {
            let _ = MFShutdown();
            CoUninitialize();
        }
    }
}

fn create_decoder() -> Result<IMFTransform, String> {
    unsafe { CoCreateInstance(&CLSID_MS_H264_DECODER, None, CLSCTX_INPROC_SERVER) }.map_err(|e| format!("h264 decoder unavailable: {e}"))
}

#[derive(Clone, Copy)]
struct Layout {
    width: u32,
    height: u32,
    coded_height: u32,
}

struct Pipeline {
    transform: IMFTransform,
    output: Option<IMFSample>,
    layout: Option<Layout>,
    reported_path: bool,
    _manager: Option<IMFDXGIDeviceManager>,
    _runtime: Runtime,
}

impl Pipeline {
    fn new() -> Result<Self, String> {
        let runtime = Runtime::start()?;
        let transform = create_decoder()?;
        let manager = attach_gpu(&transform);
        let mut pipeline = Self { transform, output: None, layout: None, reported_path: false, _manager: manager, _runtime: runtime };
        pipeline.configure().map_err(|e| format!("h264 decoder setup failed: {e}"))?;
        Ok(pipeline)
    }

    fn configure(&mut self) -> windows::core::Result<()> {
        unsafe {
            self.transform.GetAttributes()?.SetUINT32(&MF_LOW_LATENCY, 1)?;
            let input = MFCreateMediaType()?;
            input.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
            input.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_H264)?;
            self.transform.SetInputType(0, &input, 0)?;
            self.select_output()?;
            self.transform.ProcessMessage(MFT_MESSAGE_NOTIFY_BEGIN_STREAMING, 0)?;
            self.transform.ProcessMessage(MFT_MESSAGE_NOTIFY_START_OF_STREAM, 0)
        }
    }

    fn select_output(&mut self) -> windows::core::Result<()> {
        let output = unsafe {
            (0..)
                .map_while(|index| self.transform.GetOutputAvailableType(0, index).ok())
                .find(|kind| kind.GetGUID(&MF_MT_SUBTYPE).is_ok_and(|subtype| subtype == MFVideoFormat_NV12))
                .ok_or_else(|| windows::core::Error::from(MF_E_TRANSFORM_STREAM_CHANGE))?
        };
        unsafe { self.transform.SetOutputType(0, &output, 0)? };
        self.layout = layout(&output);
        let info = unsafe { self.transform.GetOutputStreamInfo(0)? };
        self.output = if info.dwFlags & MFT_OUTPUT_STREAM_PROVIDES_SAMPLES.0 as u32 != 0 {
            None
        } else {
            unsafe {
                let sample = MFCreateSample()?;
                sample.AddBuffer(&MFCreateMemoryBuffer(info.cbSize)?)?;
                Some(sample)
            }
        };
        Ok(())
    }

    fn decode(&mut self, annex_b: &[u8], back: &mut Frame) -> Result<bool, String> {
        let input = input_sample(annex_b).map_err(|e| e.to_string())?;
        let mut produced = false;
        loop {
            match unsafe { self.transform.ProcessInput(0, &input, 0) } {
                Ok(()) => break,
                Err(e) if e.code() == MF_E_NOTACCEPTING => {
                    let drained = self.drain(back)?;
                    if !drained {
                        return Err("decoder accepts no input".into());
                    }
                    produced = true;
                }
                Err(e) => return Err(format!("decode failed: {e}")),
            }
        }
        Ok(self.drain(back)? || produced)
    }

    fn drain(&mut self, back: &mut Frame) -> Result<bool, String> {
        let mut produced = false;
        loop {
            let mut buffers = [MFT_OUTPUT_DATA_BUFFER { dwStreamID: 0, pSample: ManuallyDrop::new(self.output.clone()), dwStatus: 0, pEvents: ManuallyDrop::new(None) }];
            let mut status = 0;
            let result = unsafe { self.transform.ProcessOutput(0, &mut buffers, &mut status) };
            let [buffer] = buffers;
            let sample = ManuallyDrop::into_inner(buffer.pSample);
            drop(ManuallyDrop::into_inner(buffer.pEvents));
            match result {
                Ok(()) => {
                    if let Some(sample) = sample {
                        self.copy(&sample, back)?;
                        produced = true;
                    }
                }
                Err(e) if e.code() == MF_E_TRANSFORM_NEED_MORE_INPUT => return Ok(produced),
                Err(e) if e.code() == MF_E_TRANSFORM_STREAM_CHANGE => self.select_output().map_err(|e| format!("format change failed: {e}"))?,
                Err(e) => return Err(format!("decode output failed: {e}")),
            }
        }
    }

    fn copy(&mut self, sample: &IMFSample, back: &mut Frame) -> Result<(), String> {
        let Layout { width, height, coded_height } = *self.layout.as_ref().ok_or("decoded frame without a format")?;
        let buffer = unsafe { sample.ConvertToContiguousBuffer() }.map_err(|e| e.to_string())?;
        if !self.reported_path {
            self.reported_path = true;
            let path = if buffer.cast::<IMFDXGIBuffer>().is_ok() { "gpu (dxva)" } else { "cpu" };
            log::info!("screen share decodes {width}x{height} on the {path}");
        }
        let planar = buffer.cast::<IMF2DBuffer>().map_err(|e| e.to_string())?;
        let mut scanline = std::ptr::null_mut();
        let mut pitch = 0;
        unsafe { planar.Lock2D(&mut scanline, &mut pitch) }.map_err(|e| e.to_string())?;
        let pitch = pitch.max(0) as usize;
        let filled = pitch >= width as usize && !scanline.is_null() && {
            let planes = unsafe { std::slice::from_raw_parts(scanline, pitch * coded_height as usize * 3 / 2) };
            back.fill(width, height, |rgba| nv12_to_rgba(planes, pitch, width as usize, coded_height as usize, rgba))
        };
        let _ = unsafe { planar.Unlock2D() };
        filled.then_some(()).ok_or_else(|| format!("unusable frame: {width}x{height}"))
    }

    fn flush(&mut self) {
        let _ = unsafe { self.transform.ProcessMessage(MFT_MESSAGE_COMMAND_FLUSH, 0) };
    }
}

fn layout(output: &IMFMediaType) -> Option<Layout> {
    let size = unsafe { output.GetUINT64(&MF_MT_FRAME_SIZE) }.ok()?;
    let (coded_width, coded_height) = ((size >> 32) as u32, size as u32);
    let mut area = MFVideoArea::default();
    let aperture = unsafe {
        output.GetBlob(&MF_MT_MINIMUM_DISPLAY_APERTURE, std::slice::from_raw_parts_mut(&mut area as *mut MFVideoArea as *mut u8, std::mem::size_of::<MFVideoArea>()), None)
    };
    let (width, height) = match aperture {
        Ok(()) if area.Area.cx > 0 && area.Area.cy > 0 => (area.Area.cx as u32, area.Area.cy as u32),
        _ => (coded_width, coded_height),
    };
    (width <= coded_width && height <= coded_height).then_some(Layout { width, height, coded_height })
}

fn input_sample(annex_b: &[u8]) -> windows::core::Result<IMFSample> {
    unsafe {
        let buffer = MFCreateMemoryBuffer(annex_b.len() as u32)?;
        let mut data = std::ptr::null_mut();
        buffer.Lock(&mut data, None, None)?;
        std::ptr::copy_nonoverlapping(annex_b.as_ptr(), data, annex_b.len());
        buffer.Unlock()?;
        buffer.SetCurrentLength(annex_b.len() as u32)?;
        let sample = MFCreateSample()?;
        sample.AddBuffer(&buffer)?;
        Ok(sample)
    }
}

fn attach_gpu(transform: &IMFTransform) -> Option<IMFDXGIDeviceManager> {
    unsafe {
        if transform.GetAttributes().ok()?.GetUINT32(&MF_SA_D3D11_AWARE).ok()? == 0 {
            return None;
        }
        let mut device = None;
        D3D11CreateDevice(None, D3D_DRIVER_TYPE_HARDWARE, HMODULE::default(), D3D11_CREATE_DEVICE_VIDEO_SUPPORT, None, D3D11_SDK_VERSION, Some(&mut device), None, None).ok()?;
        let device = device?;
        let _ = device.cast::<ID3D11Multithread>().ok()?.SetMultithreadProtected(true);
        let mut token = 0;
        let mut manager = None;
        MFCreateDXGIDeviceManager(&mut token, &mut manager).ok()?;
        let manager = manager?;
        manager.ResetDevice(&device, token).ok()?;
        transform.ProcessMessage(MFT_MESSAGE_SET_D3D_MANAGER, manager.as_raw() as usize).ok()?;
        Some(manager)
    }
}

fn nv12_to_rgba(planes: &[u8], pitch: usize, width: usize, coded_height: usize, rgba: &mut [u8]) {
    let (luma, chroma) = planes.split_at(pitch * coded_height);
    for (row, out) in rgba.chunks_exact_mut(width * 4).enumerate() {
        let luma_row = &luma[row * pitch..][..width];
        let chroma_row = &chroma[row / 2 * pitch..][..pitch];
        for (x, pixel) in out.chunks_exact_mut(4).enumerate() {
            let y = (luma_row[x] as i32 - 16) * 298;
            let u = chroma_row[x & !1] as i32 - 128;
            let v = chroma_row[(x & !1) + 1] as i32 - 128;
            pixel[0] = ((y + 409 * v + 128) >> 8).clamp(0, 255) as u8;
            pixel[1] = ((y - 100 * u - 208 * v + 128) >> 8).clamp(0, 255) as u8;
            pixel[2] = ((y + 516 * u + 128) >> 8).clamp(0, 255) as u8;
            pixel[3] = 255;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_keyframe_is_an_idr_slice_or_a_parameter_set() {
        assert!(starts_a_picture(&[0, 0, 0, 1, 0x67, 1, 2]));
        assert!(starts_a_picture(&[0, 0, 1, 0x65, 1]));
        assert!(!starts_a_picture(&[0, 0, 0, 1, 0x41, 1, 2]));
        assert!(!starts_a_picture(&[]));
    }

    #[test]
    fn nv12_grey_and_white_convert_to_rgba() {
        let pitch = 4;
        let mut planes = vec![16u8; pitch * 2];
        planes[1] = 235;
        planes.extend_from_slice(&[128; 4]);
        let mut rgba = vec![0; 2 * 2 * 4];
        nv12_to_rgba(&planes, pitch, 2, 2, &mut rgba);
        assert_eq!(&rgba[..8], &[0, 0, 0, 255, 255, 255, 255, 255]);
    }
}
