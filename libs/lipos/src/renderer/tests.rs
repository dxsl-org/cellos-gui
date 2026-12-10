// SPDX-License-Identifier: MIT OR Apache-2.0
use super::{clipped_damage, Renderer, TargetRenderer};
use crate::canvas::{Canvas, Color};
use crate::layout::Rect;
use crate::target::{BufferTarget, PixelRect};

#[test]
fn render_writes_bgra_pixels_and_reports_rounded_damage() {
    let mut renderer = TargetRenderer::new(BufferTarget::new(2, 1));
    renderer.render(Some(Rect::new(0.2, 0.0, 0.5, 1.0)), &mut |canvas| {
        canvas.fill_rect(Rect::new(0.0, 0.0, 1.0, 1.0), Color::bgra(1, 2, 3, 255));
    });
    let mut target = renderer.into_target();
    assert_eq!(target.pixels(), &[1, 2, 3, 255, 0, 0, 0, 0]);
    assert_eq!(
        target.take_damage(),
        Some(PixelRect {
            x: 0,
            y: 0,
            w: 1,
            h: 1
        })
    );
    assert_eq!(target.take_damage(), None);
}

#[test]
fn full_frame_damages_the_whole_target() {
    let mut renderer = TargetRenderer::new(BufferTarget::new(3, 2));
    renderer.render(None, &mut |_| {});
    let damage = renderer.into_target().take_damage();
    assert_eq!(
        damage,
        Some(PixelRect {
            x: 0,
            y: 0,
            w: 3,
            h: 2
        })
    );
}

#[test]
fn a_short_buffer_clips_instead_of_panicking() {
    let mut pixels = alloc::vec![0u8; 4 * 3];
    let mut canvas = crate::canvas::FramebufferCanvas::new(&mut pixels, 8, 2, 4);
    canvas.fill_rect(Rect::new(0.0, 0.0, 2.0, 4.0), Color::bgra(9, 9, 9, 255));
    assert_eq!(pixels, [9, 9, 9, 255, 9, 9, 9, 255, 0, 0, 0, 0]);
}

#[test]
fn damage_rounds_outward() {
    let rect = clipped_damage(Rect::new(1.2, 2.8, 3.1, 4.01), 20, 20).unwrap();
    assert_eq!((rect.x, rect.y, rect.w, rect.h), (1, 2, 4, 5));
}

#[test]
fn damage_clips_to_surface() {
    let rect = clipped_damage(Rect::new(-3.5, 8.2, 7.1, 4.1), 10, 10).unwrap();
    assert_eq!((rect.x, rect.y, rect.w, rect.h), (0, 8, 4, 2));
}

#[test]
fn damage_ignores_empty_offscreen_and_non_finite_rects() {
    assert!(clipped_damage(Rect::new(1.0, 1.0, 0.0, 2.0), 10, 10).is_none());
    assert!(clipped_damage(Rect::new(12.0, 1.0, 2.0, 2.0), 10, 10).is_none());
    assert!(clipped_damage(Rect::new(f32::NAN, 1.0, 2.0, 2.0), 10, 10).is_none());
}
