// SPDX-License-Identifier: MIT OR Apache-2.0
//! The GPU presenter's frame texture: its format, and uploads of damaged
//! rows straight from the back buffer.

use lipos::render::PixelRect;

use crate::present_gpu_device::Gpu;

/// The texture holding the whole frame, and its binding.
pub struct Frame {
    pub texture: wgpu::Texture,
    pub bind: wgpu::BindGroup,
}

/// The surface format to draw in: BGRA first (what Lipos draws), any
/// 8-bit RGB(A) otherwise (the GPU swizzles, not the CPU).
pub fn pick_format(formats: &[wgpu::TextureFormat]) -> Option<wgpu::TextureFormat> {
    use wgpu::TextureFormat as F;
    [
        F::Bgra8Unorm,
        F::Rgba8Unorm,
        F::Bgra8UnormSrgb,
        F::Rgba8UnormSrgb,
    ]
    .into_iter()
    .find(|f| formats.contains(f))
}

/// The frame texture of `size`: sRGB-encoded like the surface, so that
/// sampling and writing cancel out and pixels arrive unchanged.
pub fn frame(
    gpu: &Gpu,
    pipeline: &wgpu::RenderPipeline,
    (width, height): (u32, u32),
    surface: wgpu::TextureFormat,
) -> Frame {
    let format = if surface.has_srgb_suffix() {
        wgpu::TextureFormat::Bgra8UnormSrgb
    } else {
        wgpu::TextureFormat::Bgra8Unorm
    };
    let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("lipos frame"),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    let view = texture.create_view(&Default::default());
    let bind = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout: &pipeline.get_bind_group_layout(0),
        entries: &[wgpu::BindGroupEntry {
            binding: 0,
            resource: wgpu::BindingResource::TextureView(&view),
        }],
    });
    Frame { texture, bind }
}

/// Copy `rect` of the BGRA `pixels` (a `size` frame), clipped to it, into
/// the same place of `texture`: whole rows straight from the back buffer.
pub fn upload(
    queue: &wgpu::Queue,
    texture: &wgpu::Texture,
    pixels: &[u8],
    (width, height): (u32, u32),
    rect: PixelRect,
) {
    let Some((x, y, w, h)) = clip(rect, width, height) else {
        return;
    };
    queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture,
            mip_level: 0,
            origin: wgpu::Origin3d { x, y, z: 0 },
            aspect: wgpu::TextureAspect::All,
        },
        &pixels[((y * width + x) * 4) as usize..],
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(width * 4),
            rows_per_image: None,
        },
        wgpu::Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        },
    );
}

/// `rect` inside a `width` × `height` frame as `(x, y, w, h)`; `None` when
/// nothing of it is inside.
fn clip(rect: PixelRect, width: u32, height: u32) -> Option<(u32, u32, u32, u32)> {
    let span = |start: i32, len: u32, end: u32| {
        let a = i64::from(start).clamp(0, i64::from(end));
        let b = (i64::from(start) + i64::from(len)).clamp(0, i64::from(end));
        (b > a).then(|| (a as u32, (b - a) as u32))
    };
    let (x, w) = span(rect.x, rect.w, width)?;
    let (y, h) = span(rect.y, rect.h, height)?;
    Some((x, y, w, h))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rects_are_clipped_to_the_frame() {
        let r = |x, y, w, h| PixelRect { x, y, w, h };
        assert_eq!(clip(r(-5, 2, 10, 3), 8, 4), Some((0, 2, 5, 2)));
        assert_eq!(clip(r(6, 0, 10, 10), 8, 4), Some((6, 0, 2, 4)));
        assert_eq!(clip(r(9, 0, 3, 3), 8, 4), None);
        assert_eq!(clip(r(0, 0, 0, 3), 8, 4), None);
    }

    #[test]
    fn bgra_is_preferred_and_srgb_is_taken_when_alone() {
        use wgpu::TextureFormat as F;
        assert_eq!(
            pick_format(&[F::Rgba8Unorm, F::Bgra8Unorm]),
            Some(F::Bgra8Unorm)
        );
        assert_eq!(pick_format(&[F::Bgra8UnormSrgb]), Some(F::Bgra8UnormSrgb));
        assert_eq!(pick_format(&[F::Rgb10a2Unorm]), None);
    }
}
