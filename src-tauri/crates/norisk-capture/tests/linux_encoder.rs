#![cfg(target_os = "linux")]

use norisk_capture::linux::encoder::{codec_name, find_render_node, vendor_encoder, RenderNode};
use norisk_ipc::{ClipCodec, EncoderPreference};

#[test]
fn maps_gpu_vendors_to_encoders() {
    assert_eq!(vendor_encoder("0x1002\n"), Some(EncoderPreference::Amf));
    assert_eq!(vendor_encoder("0x8086"), Some(EncoderPreference::QuickSync));
    assert_eq!(vendor_encoder("0x10de"), None);
    assert_eq!(codec_name(ClipCodec::H264, EncoderPreference::Amf), Some("h264_vaapi"));
    assert_eq!(codec_name(ClipCodec::Av1, EncoderPreference::QuickSync), Some("av1_vaapi"));
}

#[test]
fn picks_the_first_amd_or_intel_render_node() {
    let root = std::env::temp_dir().join(format!("nrc-drm-{}", std::process::id()));
    for (node, vendor) in [("renderD128", "0x10de"), ("renderD129", "0x1002"), ("renderD130", "0x8086")] {
        std::fs::create_dir_all(root.join(node).join("device")).unwrap();
        std::fs::write(root.join(node).join("device/vendor"), vendor).unwrap();
    }
    std::fs::create_dir_all(root.join("card0")).unwrap();
    let found = find_render_node(&root);
    std::fs::remove_dir_all(&root).unwrap();
    assert_eq!(
        found,
        Some(RenderNode { path: "/dev/dri/renderD129".into(), encoder: EncoderPreference::Amf })
    );
}

#[test]
fn has_no_render_node_on_nvidia_only_systems() {
    let root = std::env::temp_dir().join(format!("nrc-drm-nv-{}", std::process::id()));
    std::fs::create_dir_all(root.join("renderD128/device")).unwrap();
    std::fs::write(root.join("renderD128/device/vendor"), "0x10de").unwrap();
    let found = find_render_node(&root);
    std::fs::remove_dir_all(&root).unwrap();
    assert_eq!(found, None);
}
