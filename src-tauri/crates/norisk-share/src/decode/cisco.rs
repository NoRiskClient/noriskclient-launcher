use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

pub const VERSION: &str = "2.7.0";
const SONAME: u32 = 8;
const SHA256: &str = "1522f873a482923c5ec018a4415e1866898197528828c50f90fd300c94620df3";
const HOST: &str = "http://ciscobinary.openh264.org";

pub fn library_name() -> String {
    format!("libopenh264-{VERSION}-linux64.{SONAME}.so")
}

pub fn download_url() -> String {
    format!("{HOST}/{}.bz2", library_name())
}

pub fn library_path(dir: &Path) -> PathBuf {
    dir.join(library_name())
}

fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|byte| format!("{byte:02x}")).collect()
}

pub fn verify(bytes: &[u8]) -> Result<(), String> {
    let actual = sha256_hex(bytes);
    if actual == SHA256 {
        Ok(())
    } else {
        Err(format!("openh264 {VERSION} hash mismatch: {actual}"))
    }
}

#[cfg(target_os = "linux")]
pub use linux::CiscoOpenH264;

#[cfg(target_os = "linux")]
mod linux {
    use std::fs;
    use std::io::Read;
    use std::path::{Path, PathBuf};
    use std::sync::mpsc::{self, Receiver, TryRecvError};
    use std::sync::Mutex;
    use std::time::Duration;

    use bzip2::read::BzDecoder;
    use openh264::decoder::{Decoder as H264Decoder, DecoderConfig};
    use openh264::formats::YUVSource;
    use openh264::OpenH264API;

    use super::{download_url, library_path, verify, VERSION};
    use crate::decode::Decoder;
    use crate::frame::{Frame, LatestFrame};

    pub const LICENSE_URL: &str = "http://www.openh264.org/BINARY_LICENSE.txt";
    static FETCH: Mutex<()> = Mutex::new(());
    const MAX_LIBRARY_BYTES: u64 = 16 * 1024 * 1024;
    const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
    const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(60);

    enum State {
        Loading(Receiver<Result<PathBuf, String>>),
        Ready(H264Decoder),
        Failed(String),
    }

    pub struct CiscoOpenH264 {
        state: State,
        back: Frame,
    }

    impl CiscoOpenH264 {
        pub fn new() -> Result<Self, String> {
            let dir = std::env::current_dir().map_err(|e| e.to_string())?.join("NoRiskClient").join("codecs");
            Self::in_dir(dir)
        }

        pub fn in_dir(dir: PathBuf) -> Result<Self, String> {
            let (sender, receiver) = mpsc::channel();
            std::thread::Builder::new()
                .name("nrc-openh264-fetch".into())
                .spawn(move || {
                    let _ = sender.send(ensure_library(&dir));
                })
                .map_err(|e| e.to_string())?;
            Ok(Self { state: State::Loading(receiver), back: Frame::default() })
        }

        pub fn load(&mut self, timeout: Duration) -> Result<(), String> {
            if let State::Loading(receiver) = &self.state {
                let loaded = receiver.recv_timeout(timeout).map_err(|e| e.to_string());
                self.state.settle(loaded.and_then(|loaded| loaded));
            }
            self.state.poll().map(|_| ())
        }
    }

    impl State {
        fn settle(&mut self, loaded: Result<PathBuf, String>) {
            *self = match loaded.and_then(|path| open(&path)) {
                Ok(decoder) => State::Ready(decoder),
                Err(e) => State::Failed(e),
            };
        }

        fn poll(&mut self) -> Result<Option<&mut H264Decoder>, String> {
            if let State::Loading(receiver) = self {
                match receiver.try_recv() {
                    Err(TryRecvError::Empty) => return Ok(None),
                    Err(TryRecvError::Disconnected) => self.settle(Err("openh264 download stopped".into())),
                    Ok(loaded) => self.settle(loaded),
                }
            }
            match self {
                State::Ready(decoder) => Ok(Some(decoder)),
                State::Failed(e) => Err(e.clone()),
                State::Loading(_) => Ok(None),
            }
        }
    }

    impl Decoder for CiscoOpenH264 {
        fn decode(&mut self, annex_b: &[u8], into: &LatestFrame) -> Result<bool, String> {
            let Some(decoder) = self.state.poll()? else { return Ok(false) };
            let Some(yuv) = decoder.decode(annex_b).map_err(|e| e.to_string())? else {
                return Ok(false);
            };
            let (width, height) = yuv.dimensions();
            if !self.back.fill(width as u32, height as u32, |rgba| yuv.write_rgba8(rgba)) {
                return Err(format!("frame too large: {width}x{height}"));
            }
            into.publish(&mut self.back);
            Ok(true)
        }

        fn failure(&self) -> Option<String> {
            match &self.state {
                State::Failed(e) => Some(e.clone()),
                _ => None,
            }
        }
    }

    fn open(path: &Path) -> Result<H264Decoder, String> {
        let api = OpenH264API::from_blob_path(path).map_err(|e| e.to_string())?;
        H264Decoder::with_api_config(api, DecoderConfig::new()).map_err(|e| e.to_string())
    }

    fn ensure_library(dir: &Path) -> Result<PathBuf, String> {
        let _fetching = FETCH.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let path = library_path(dir);
        if fs::read(&path).is_ok_and(|bytes| verify(&bytes).is_ok()) {
            return Ok(path);
        }
        log::info!("downloading Cisco openh264 {VERSION}, licensed under {LICENSE_URL}");
        let library = download()?;
        verify(&library)?;
        fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        let partial = path.with_extension(format!("{}.part", std::process::id()));
        fs::write(&partial, &library).map_err(|e| e.to_string())?;
        fs::rename(&partial, &path).map_err(|e| e.to_string())?;
        Ok(path)
    }

    fn download() -> Result<Vec<u8>, String> {
        let response = ureq::AgentBuilder::new()
            .timeout_connect(CONNECT_TIMEOUT)
            .timeout(DOWNLOAD_TIMEOUT)
            .build()
            .get(&download_url())
            .call()
            .map_err(|e| format!("openh264 download failed: {e}"))?;
        let mut library = Vec::new();
        BzDecoder::new(response.into_reader())
            .take(MAX_LIBRARY_BYTES)
            .read_to_end(&mut library)
            .map_err(|e| format!("openh264 download failed: {e}"))?;
        Ok(library)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn urls_and_paths_follow_ciscos_scheme() {
        assert_eq!(download_url(), "http://ciscobinary.openh264.org/libopenh264-2.7.0-linux64.8.so.bz2");
        assert_eq!(library_path(Path::new("codecs")), Path::new("codecs").join("libopenh264-2.7.0-linux64.8.so"));
    }

    #[test]
    fn only_the_pinned_binary_passes() {
        assert_eq!(sha256_hex(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        assert!(verify(b"not openh264").unwrap_err().contains("hash mismatch"));
    }
}
