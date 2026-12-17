use std::mem::ManuallyDrop;

use windows::core::{Interface, GUID, VARIANT};
use windows::Win32::Foundation::LUID;
use windows::Win32::Graphics::Direct3D11::{ID3D11Device, ID3D11Texture2D};
use windows::Win32::Graphics::Dxgi::IDXGIDevice;
use windows::Win32::Media::MediaFoundation::{
    eAVEncCommonRateControlMode_CBR, eAVEncH264VProfile_Base, ICodecAPI, IMFActivate, IMFDXGIDeviceManager, IMFMediaEventGenerator, IMFSample, IMFTransform, METransformHaveOutput, METransformNeedInput,
    MFCreateDXGIDeviceManager, MFCreateDXGISurfaceBuffer, MFCreateMediaType, MFCreateMemoryBuffer, MFCreateSample, MFMediaType_Video, MFSampleExtension_CleanPoint, MFTEnumEx, MFVideoFormat_H264,
    MFVideoFormat_NV12, MFVideoInterlace_Progressive, CODECAPI_AVEncCommonMeanBitRate, CODECAPI_AVEncCommonRateControlMode, CODECAPI_AVEncMPVDefaultBPictureCount, CODECAPI_AVEncMPVGOPSize,
    CODECAPI_AVEncVideoForceKeyFrame, CODECAPI_AVLowLatencyMode, MFT_CATEGORY_VIDEO_ENCODER, MFT_ENUM_ADAPTER_LUID, MFT_ENUM_FLAG_HARDWARE, MFT_ENUM_FLAG_SORTANDFILTER, MFT_FRIENDLY_NAME_Attribute,
    MFT_MESSAGE_NOTIFY_BEGIN_STREAMING, MFT_MESSAGE_NOTIFY_END_OF_STREAM, MFT_MESSAGE_NOTIFY_START_OF_STREAM, MFT_MESSAGE_SET_D3D_MANAGER, MFT_OUTPUT_DATA_BUFFER, MFT_OUTPUT_STREAM_PROVIDES_SAMPLES,
    MFT_REGISTER_TYPE_INFO, MF_EVENT_FLAG_NO_WAIT, MF_E_NO_EVENTS_AVAILABLE, MF_E_TRANSFORM_NEED_MORE_INPUT, MF_E_TRANSFORM_STREAM_CHANGE, MF_LOW_LATENCY, MF_MT_AVG_BITRATE, MF_MT_FRAME_RATE,
    MF_MT_FRAME_SIZE, MF_MT_INTERLACE_MODE, MF_MT_MAJOR_TYPE, MF_MT_MPEG2_PROFILE, MF_MT_MPEG_SEQUENCE_HEADER, MF_MT_PIXEL_ASPECT_RATIO, MF_MT_SUBTYPE, MF_TRANSFORM_ASYNC_UNLOCK,
};
use windows::Win32::System::Com::CoTaskMemFree;

const NAL_SPS: u8 = 7;
const OUTPUT_BUFFER: u32 = 1 << 20;
const KEYFRAME_SECONDS: u32 = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Settings {
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub bitrate: u32,
}

pub struct Encoded {
    pub annex_b: Vec<u8>,
    pub time_100ns: i64,
    pub keyframe: bool,
}

pub enum Step {
    NeedInput,
    Output(Encoded),
    Idle,
}

pub struct Encoder {
    transform: IMFTransform,
    events: IMFMediaEventGenerator,
    codec: Option<ICodecAPI>,
    sequence_header: Vec<u8>,
    frame_100ns: i64,
    _manager: IMFDXGIDeviceManager,
}

impl Encoder {
    pub fn new(device: &ID3D11Device, settings: Settings) -> Result<Self, String> {
        let luid = adapter_luid(device);
        let mut last_error = "no hardware h264 encoder on this computer".to_owned();
        for activate in hardware_encoders(luid) {
            let name = friendly_name(&activate);
            match Self::open(&activate, device, settings) {
                Ok(encoder) => {
                    log::info!("screen share encodes {}x{}@{} at {} kbit/s on {name}", settings.width, settings.height, settings.fps, settings.bitrate / 1000);
                    return Ok(encoder);
                }
                Err(e) => {
                    log::warn!("screen share encoder {name} refused: {e}");
                    last_error = format!("{name}: {e}");
                    let _ = unsafe { activate.ShutdownObject() };
                }
            }
        }
        Err(last_error)
    }

    fn open(activate: &IMFActivate, device: &ID3D11Device, settings: Settings) -> windows::core::Result<Self> {
        unsafe {
            let transform: IMFTransform = activate.ActivateObject()?;
            let attributes = transform.GetAttributes()?;
            attributes.SetUINT32(&MF_TRANSFORM_ASYNC_UNLOCK, 1)?;
            let _ = attributes.SetUINT32(&MF_LOW_LATENCY, 1);
            let mut token = 0;
            let mut manager = None;
            MFCreateDXGIDeviceManager(&mut token, &mut manager)?;
            let manager = manager.ok_or_else(windows::core::Error::empty)?;
            manager.ResetDevice(device, token)?;
            transform.ProcessMessage(MFT_MESSAGE_SET_D3D_MANAGER, manager.as_raw() as usize)?;
            let codec = transform.cast::<ICodecAPI>().ok();
            if let Some(codec) = &codec {
                configure(codec, settings);
            }
            let output = MFCreateMediaType()?;
            output.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
            output.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_H264)?;
            output.SetUINT32(&MF_MT_AVG_BITRATE, settings.bitrate)?;
            output.SetUINT64(&MF_MT_FRAME_SIZE, pair(settings.width, settings.height))?;
            output.SetUINT64(&MF_MT_FRAME_RATE, pair(settings.fps, 1))?;
            output.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, pair(1, 1))?;
            output.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
            output.SetUINT32(&MF_MT_MPEG2_PROFILE, eAVEncH264VProfile_Base.0 as u32)?;
            transform.SetOutputType(0, &output, 0)?;
            let input = MFCreateMediaType()?;
            input.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
            input.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_NV12)?;
            input.SetUINT64(&MF_MT_FRAME_SIZE, pair(settings.width, settings.height))?;
            input.SetUINT64(&MF_MT_FRAME_RATE, pair(settings.fps, 1))?;
            input.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, pair(1, 1))?;
            input.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
            transform.SetInputType(0, &input, 0)?;
            let events = transform.cast::<IMFMediaEventGenerator>()?;
            transform.ProcessMessage(MFT_MESSAGE_NOTIFY_BEGIN_STREAMING, 0)?;
            transform.ProcessMessage(MFT_MESSAGE_NOTIFY_START_OF_STREAM, 0)?;
            let mut encoder = Self { transform, events, codec, sequence_header: Vec::new(), frame_100ns: 10_000_000 / settings.fps.max(1) as i64, _manager: manager };
            encoder.read_sequence_header();
            Ok(encoder)
        }
    }

    pub fn step(&mut self) -> Result<Step, String> {
        let event = match unsafe { self.events.GetEvent(MF_EVENT_FLAG_NO_WAIT) } {
            Ok(event) => event,
            Err(e) if e.code() == MF_E_NO_EVENTS_AVAILABLE => return Ok(Step::Idle),
            Err(e) => return Err(format!("encoder event failed: {e}")),
        };
        let kind = unsafe { event.GetType() }.map_err(|e| e.to_string())?;
        if kind == METransformNeedInput.0 as u32 {
            Ok(Step::NeedInput)
        } else if kind == METransformHaveOutput.0 as u32 {
            self.output()
        } else {
            Ok(Step::Idle)
        }
    }

    pub fn encode(&mut self, texture: &ID3D11Texture2D, time_100ns: i64, keyframe: bool) -> Result<(), String> {
        unsafe {
            if keyframe {
                if let Some(codec) = &self.codec {
                    let _ = codec.SetValue(&CODECAPI_AVEncVideoForceKeyFrame, &VARIANT::from(1u32));
                }
            }
            let buffer = MFCreateDXGISurfaceBuffer(&ID3D11Texture2D::IID, texture, 0, false).map_err(|e| e.to_string())?;
            let sample = MFCreateSample().map_err(|e| e.to_string())?;
            sample.AddBuffer(&buffer).map_err(|e| e.to_string())?;
            sample.SetSampleTime(time_100ns).map_err(|e| e.to_string())?;
            sample.SetSampleDuration(self.frame_100ns).map_err(|e| e.to_string())?;
            self.transform.ProcessInput(0, &sample, 0).map_err(|e| format!("encode failed: {e}"))
        }
    }

    fn output(&mut self) -> Result<Step, String> {
        let info = unsafe { self.transform.GetOutputStreamInfo(0) }.map_err(|e| e.to_string())?;
        let provided = if info.dwFlags & MFT_OUTPUT_STREAM_PROVIDES_SAMPLES.0 as u32 != 0 { None } else { Some(output_sample(info.cbSize.max(OUTPUT_BUFFER)).map_err(|e| e.to_string())?) };
        let mut buffers = [MFT_OUTPUT_DATA_BUFFER { dwStreamID: 0, pSample: ManuallyDrop::new(provided), dwStatus: 0, pEvents: ManuallyDrop::new(None) }];
        let mut status = 0;
        let result = unsafe { self.transform.ProcessOutput(0, &mut buffers, &mut status) };
        let [buffer] = buffers;
        let sample = ManuallyDrop::into_inner(buffer.pSample);
        drop(ManuallyDrop::into_inner(buffer.pEvents));
        match result {
            Ok(()) => sample.map_or(Ok(Step::Idle), |sample| self.read(&sample).map(Step::Output)),
            Err(e) if e.code() == MF_E_TRANSFORM_NEED_MORE_INPUT => Ok(Step::Idle),
            Err(e) if e.code() == MF_E_TRANSFORM_STREAM_CHANGE => {
                self.renegotiate().map_err(|e| format!("encoder format change failed: {e}"))?;
                Ok(Step::Idle)
            }
            Err(e) => Err(format!("encoder output failed: {e}")),
        }
    }

    fn renegotiate(&mut self) -> windows::core::Result<()> {
        unsafe {
            let kind = self.transform.GetOutputAvailableType(0, 0)?;
            self.transform.SetOutputType(0, &kind, 0)?;
        }
        self.read_sequence_header();
        Ok(())
    }

    fn read_sequence_header(&mut self) {
        let Ok(kind) = (unsafe { self.transform.GetOutputCurrentType(0) }) else { return };
        let size = unsafe { kind.GetBlobSize(&MF_MT_MPEG_SEQUENCE_HEADER) }.unwrap_or(0);
        let mut header = vec![0; size as usize];
        if size > 0 && unsafe { kind.GetBlob(&MF_MT_MPEG_SEQUENCE_HEADER, &mut header, None) }.is_ok() {
            self.sequence_header = header;
        }
    }

    fn read(&mut self, sample: &IMFSample) -> Result<Encoded, String> {
        unsafe {
            let keyframe = sample.GetUINT32(&MFSampleExtension_CleanPoint).unwrap_or(0) != 0;
            let time_100ns = sample.GetSampleTime().unwrap_or(0);
            let buffer = sample.ConvertToContiguousBuffer().map_err(|e| e.to_string())?;
            let mut data = std::ptr::null_mut();
            let mut length = 0;
            buffer.Lock(&mut data, None, Some(&mut length)).map_err(|e| e.to_string())?;
            let bytes = std::slice::from_raw_parts(data, length as usize).to_vec();
            let _ = buffer.Unlock();
            Ok(Encoded { annex_b: with_parameter_sets(bytes, keyframe, &self.sequence_header), time_100ns, keyframe })
        }
    }
}

impl Drop for Encoder {
    fn drop(&mut self) {
        unsafe {
            let _ = self.transform.ProcessMessage(MFT_MESSAGE_NOTIFY_END_OF_STREAM, 0);
            let _ = self.transform.ProcessMessage(MFT_MESSAGE_SET_D3D_MANAGER, 0);
        }
    }
}

unsafe fn configure(codec: &ICodecAPI, settings: Settings) {
    let values: [(&GUID, VARIANT); 5] = [
        (&CODECAPI_AVEncCommonRateControlMode, VARIANT::from(eAVEncCommonRateControlMode_CBR.0 as u32)),
        (&CODECAPI_AVEncCommonMeanBitRate, VARIANT::from(settings.bitrate)),
        (&CODECAPI_AVLowLatencyMode, VARIANT::from(true)),
        (&CODECAPI_AVEncMPVGOPSize, VARIANT::from(settings.fps * KEYFRAME_SECONDS)),
        (&CODECAPI_AVEncMPVDefaultBPictureCount, VARIANT::from(0u32)),
    ];
    for (api, value) in values {
        if let Err(e) = codec.SetValue(api, &value) {
            log::debug!("screen share encoder ignores {api:?}: {e}");
        }
    }
}

pub fn hardware_available() -> bool {
    !hardware_encoders(None).is_empty()
}

fn hardware_encoders(luid: Option<LUID>) -> Vec<IMFActivate> {
    let input = MFT_REGISTER_TYPE_INFO { guidMajorType: MFMediaType_Video, guidSubtype: MFVideoFormat_NV12 };
    let output = MFT_REGISTER_TYPE_INFO { guidMajorType: MFMediaType_Video, guidSubtype: MFVideoFormat_H264 };
    let mut list = std::ptr::null_mut();
    let mut count = 0;
    let found = unsafe { MFTEnumEx(MFT_CATEGORY_VIDEO_ENCODER, MFT_ENUM_FLAG_HARDWARE | MFT_ENUM_FLAG_SORTANDFILTER, Some(&input), Some(&output), &mut list, &mut count) };
    if found.is_err() || list.is_null() {
        return Vec::new();
    }
    let mut encoders: Vec<IMFActivate> = unsafe { std::slice::from_raw_parts_mut(list, count as usize) }.iter_mut().filter_map(Option::take).collect();
    unsafe { CoTaskMemFree(Some(list as *const _)) };
    encoders.sort_by_key(|activate| luid.is_none() || encoder_luid(activate) != luid);
    encoders
}

fn encoder_luid(activate: &IMFActivate) -> Option<LUID> {
    let mut luid = LUID::default();
    let bytes = unsafe { std::slice::from_raw_parts_mut(&mut luid as *mut LUID as *mut u8, std::mem::size_of::<LUID>()) };
    unsafe { activate.GetBlob(&MFT_ENUM_ADAPTER_LUID, bytes, None) }.ok().map(|_| luid)
}

fn adapter_luid(device: &ID3D11Device) -> Option<LUID> {
    let adapter = unsafe { device.cast::<IDXGIDevice>().ok()?.GetAdapter() }.ok()?;
    Some(unsafe { adapter.GetDesc() }.ok()?.AdapterLuid)
}

fn friendly_name(activate: &IMFActivate) -> String {
    let mut name = [0u16; 128];
    let mut length = 0;
    match unsafe { activate.GetString(&MFT_FRIENDLY_NAME_Attribute, &mut name, Some(&mut length)) } {
        Ok(()) => String::from_utf16_lossy(&name[..length as usize]),
        Err(_) => "hardware h264 encoder".to_owned(),
    }
}

fn output_sample(size: u32) -> windows::core::Result<IMFSample> {
    unsafe {
        let sample = MFCreateSample()?;
        sample.AddBuffer(&MFCreateMemoryBuffer(size)?)?;
        Ok(sample)
    }
}

fn pair(high: u32, low: u32) -> u64 {
    ((high as u64) << 32) | low as u64
}

pub(super) fn has_sps(annex_b: &[u8]) -> bool {
    annex_b.windows(4).any(|w| w[..3] == [0, 0, 1] && w[3] & 0x1f == NAL_SPS)
}

fn with_parameter_sets(frame: Vec<u8>, keyframe: bool, sequence_header: &[u8]) -> Vec<u8> {
    if !keyframe || sequence_header.is_empty() || has_sps(&frame) {
        return frame;
    }
    let mut out = Vec::with_capacity(sequence_header.len() + frame.len());
    out.extend_from_slice(sequence_header);
    out.extend_from_slice(&frame);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keyframes_without_sps_get_the_sequence_header() {
        let header = [0, 0, 0, 1, 0x67, 1, 0, 0, 0, 1, 0x68, 2];
        let idr = vec![0, 0, 0, 1, 0x65, 9];
        assert_eq!(with_parameter_sets(idr.clone(), true, &header), [&header[..], &idr[..]].concat());
        assert_eq!(with_parameter_sets(idr.clone(), false, &header), idr);
        let full = [&header[..], &idr[..]].concat();
        assert_eq!(with_parameter_sets(full.clone(), true, &header), full);
        assert_eq!(with_parameter_sets(idr.clone(), true, &[]), idr);
    }

    #[test]
    fn frame_size_and_rate_pack_high_then_low() {
        assert_eq!(pair(1920, 1080), (1920u64 << 32) | 1080);
    }
}
