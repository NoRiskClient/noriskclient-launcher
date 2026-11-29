#![cfg(windows)]

use norisk_capture::capture::flip::*;
use norisk_capture::capture::device::CaptureDevice;
use windows::Win32::Graphics::Direct3D11::D3D11_BIND_SHADER_RESOURCE;
use windows::Win32::Graphics::Direct3D11::D3D11_TEXTURE2D_DESC;
use windows::Win32::Graphics::Direct3D11::ID3D11Texture2D;

use windows::Win32::Graphics::Direct3D11::{
    D3D11_CPU_ACCESS_READ, D3D11_MAP_READ, D3D11_SUBRESOURCE_DATA, D3D11_USAGE_STAGING,
};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};

const WIDTH: u32 = 4;
const HEIGHT: u32 = 4;

#[test]
#[ignore = "needs a real graphics device"]
fn the_shader_turns_a_picture_upside_down() {
    let device = CaptureDevice::new_default().expect("a graphics device");
    let flipper = Flipper::new(&device).expect("the flip shader builds");

    let rows: Vec<u8> = (0..HEIGHT)
        .flat_map(|row| {
            let shade = (row as u8 + 1) * 40;
            std::iter::repeat([shade, shade, shade, 255])
                .take(WIDTH as usize)
                .flatten()
        })
        .collect();

    let source = texture(&device, &rows);
    let flipped = flipper.flip(&source, (WIDTH, HEIGHT)).expect("the flip runs");
    let out = read_back(&device, &flipped);

    let shade_of = |data: &[u8], row: u32| data[(row * WIDTH * 4) as usize];
    for row in 0..HEIGHT {
        assert_eq!(
            shade_of(&out, row),
            shade_of(&rows, HEIGHT - 1 - row),
            "row {row} should hold what row {} held before",
            HEIGHT - 1 - row
        );
    }
}

fn texture(device: &CaptureDevice, pixels: &[u8]) -> ID3D11Texture2D {
    let desc = D3D11_TEXTURE2D_DESC {
        Width: WIDTH,
        Height: HEIGHT,
        MipLevels: 1,
        ArraySize: 1,
        Format: DXGI_FORMAT_B8G8R8A8_UNORM,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32,
        ..Default::default()
    };
    let data = D3D11_SUBRESOURCE_DATA {
        pSysMem: pixels.as_ptr() as *const _,
        SysMemPitch: WIDTH * 4,
        SysMemSlicePitch: 0,
    };

    let mut texture = None;
    unsafe {
        device
            .device
            .CreateTexture2D(&desc, Some(&data), Some(&mut texture))
            .expect("the source texture");
    }
    texture.expect("a source texture")
}

fn read_back(device: &CaptureDevice, source: &ID3D11Texture2D) -> Vec<u8> {
    let desc = D3D11_TEXTURE2D_DESC {
        Width: WIDTH,
        Height: HEIGHT,
        MipLevels: 1,
        ArraySize: 1,
        Format: DXGI_FORMAT_B8G8R8A8_UNORM,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        Usage: D3D11_USAGE_STAGING,
        CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
        ..Default::default()
    };

    let mut staging = None;
    unsafe {
        device
            .device
            .CreateTexture2D(&desc, None, Some(&mut staging))
            .expect("a staging texture");
    }
    let staging: ID3D11Texture2D = staging.expect("a staging texture");

    let mut out = vec![0u8; (WIDTH * HEIGHT * 4) as usize];
    unsafe {
        device.context.CopyResource(&staging, source);
        let mut mapped = Default::default();
        device
            .context
            .Map(&staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped))
            .expect("the staging texture maps");

        for row in 0..HEIGHT as usize {
            let from = (mapped.pData as *const u8).add(row * mapped.RowPitch as usize);
            let to = &mut out[row * WIDTH as usize * 4..][..WIDTH as usize * 4];
            std::ptr::copy_nonoverlapping(from, to.as_mut_ptr(), to.len());
        }

        device.context.Unmap(&staging, 0);
    }
    out
}
