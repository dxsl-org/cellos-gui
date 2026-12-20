// SPDX-License-Identifier: MIT OR Apache-2.0
//! Headless BGRA texture readback with 256-byte row alignment stripping.

use std::sync::mpsc;

use crate::device::Gpu;

/// Read `texture` (`width × height`, `Bgra8Unorm`) back into tightly packed
/// BGRA bytes (`width * height * 4`).
pub fn read_texture_bgra(gpu: &Gpu, texture: &wgpu::Texture, width: u32, height: u32) -> Vec<u8> {
    if width == 0 || height == 0 {
        return Vec::new();
    }
    let unpadded = width * 4;
    let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
    let padded = unpadded.div_ceil(align) * align;
    let size = u64::from(padded) * u64::from(height);

    let staging = gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("lipos-wgpu readback"),
        size,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });

    let mut encoder = gpu
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("lipos-wgpu readback"),
        });
    encoder.copy_texture_to_buffer(
        wgpu::TexelCopyTextureInfo {
            texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::TexelCopyBufferInfo {
            buffer: &staging,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(padded),
                rows_per_image: Some(height),
            },
        },
        wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
    );
    let submission = gpu.queue.submit([encoder.finish()]);

    let slice = staging.slice(..);
    let (tx, rx) = mpsc::channel();
    slice.map_async(wgpu::MapMode::Read, move |res| {
        let _ = tx.send(res);
    });
    let _ = gpu.device.poll(wgpu::PollType::Wait {
        submission_index: submission,
        timeout: None,
    });
    if !matches!(rx.recv(), Ok(Ok(()))) {
        return vec![0; (unpadded * height) as usize];
    }

    let Ok(mapped) = slice.get_mapped_range() else {
        return vec![0; (unpadded * height) as usize];
    };
    let mut out = Vec::with_capacity((unpadded * height) as usize);
    for row in 0..height as usize {
        let start = row * padded as usize;
        out.extend_from_slice(&mapped[start..start + unpadded as usize]);
    }
    drop(mapped);
    staging.unmap();
    out
}
