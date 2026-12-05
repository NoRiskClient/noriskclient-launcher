use std::ffi::{c_uint, CStr};

const DISABLE_DMABUF_SINK: &str = "WEBKIT_GST_DMABUF_SINK_DISABLED";

fn version(name: &CStr) -> Option<u32> {
    unsafe {
        let found = libc::dlsym(libc::RTLD_DEFAULT, name.as_ptr());
        if found.is_null() {
            return None;
        }
        let get: unsafe extern "C" fn() -> c_uint = std::mem::transmute(found);
        Some(get())
    }
}

fn gstreamer() -> Option<(u32, u32)> {
    unsafe {
        let found = libc::dlsym(libc::RTLD_DEFAULT, c"gst_version".as_ptr());
        if found.is_null() {
            return None;
        }
        let get: unsafe extern "C" fn(*mut c_uint, *mut c_uint, *mut c_uint, *mut c_uint) = std::mem::transmute(found);
        let (mut major, mut minor, mut micro, mut nano) = (0, 0, 0, 0);
        get(&mut major, &mut minor, &mut micro, &mut nano);
        Some((major, minor))
    }
}

pub fn video_sink_is_broken(webkit: (u32, u32), gstreamer: (u32, u32)) -> bool {
    gstreamer >= (1, 28) && webkit < (2, 54)
}

pub fn prepare() -> Option<String> {
    if std::env::var_os(DISABLE_DMABUF_SINK).is_some() {
        return None;
    }
    let webkit = (version(c"webkit_get_major_version")?, version(c"webkit_get_minor_version")?);
    let gstreamer = gstreamer()?;
    if !video_sink_is_broken(webkit, gstreamer) {
        return None;
    }
    std::env::set_var(DISABLE_DMABUF_SINK, "1");
    Some(format!(
        "WebKitGTK {}.{} renders software-decoded video black with GStreamer {}.{}, so videos skip the DMA-BUF sink",
        webkit.0, webkit.1, gstreamer.0, gstreamer.1
    ))
}

#[cfg(test)]
mod tests {
    use super::video_sink_is_broken;

    #[test]
    fn only_affected_webkit_and_gstreamer_pairs_skip_the_sink() {
        assert!(video_sink_is_broken((2, 52), (1, 28)));
        assert!(video_sink_is_broken((2, 50), (1, 30)));
        assert!(!video_sink_is_broken((2, 54), (1, 28)));
        assert!(!video_sink_is_broken((2, 52), (1, 26)));
    }
}
