// SPDX-License-Identifier: MIT OR Apache-2.0
//! Surface format selection and bind-group binding for the GPU frame presenter.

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

/// Bind `view` (`Bgra8Unorm` or `Bgra8UnormSrgb`) to the presenter's blit
/// pipeline layout at binding 0.
pub fn bind_frame_view(
    device: &wgpu::Device,
    pipeline: &wgpu::RenderPipeline,
    view: &wgpu::TextureView,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("lipos-winit frame bind"),
        layout: &pipeline.get_bind_group_layout(0),
        entries: &[wgpu::BindGroupEntry {
            binding: 0,
            resource: wgpu::BindingResource::TextureView(view),
        }],
    })
}

#[cfg(test)]
mod tests {
    use super::pick_format;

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
