// SPDX-License-Identifier: MIT OR Apache-2.0
//! Steady-state drawing allocates nothing: a counting global allocator
//! (this test binary only) watches texture updates, draws, decodes and
//! layers that need no buffer.

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

use lipos::layout::Rect;
use lipos::math::Affine;
use lipos::render::{Canvas, Color, FramebufferCanvas, LayerStyle, MipCache, Texture};

struct Counting;

thread_local! {
    /// Allocations on this thread while counting, and the largest one.
    static COUNT: Cell<Option<(usize, usize)>> = const { Cell::new(None) };
}

// SAFETY: forwards to `System`; the counter is a thread-local `Cell`
// (const-initialised, so touching it never allocates).
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let _ = COUNT.try_with(|c| {
            if let Some((n, max)) = c.get() {
                c.set(Some((n + 1, max.max(layout.size()))));
            }
        });
        // SAFETY: the caller's layout contract is passed on unchanged.
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        // SAFETY: `ptr` came from `System.alloc` with this layout.
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

/// `(allocations, largest)` made by `f` on this thread.
fn counted(f: impl FnOnce()) -> (usize, usize) {
    COUNT.with(|c| c.set(Some((0, 0))));
    f();
    COUNT.with(|c| c.take()).unwrap()
}

/// `frames` screencast frames into one texture, drawn at full size and at a
/// quarter (through the halvings) on one long-lived canvas, as a renderer
/// does; returns the allocations after warm-up.
fn soak(frames: u32) -> usize {
    const W: u32 = 160;
    const H: u32 = 96;
    let texture = Texture::new(W, H);
    let mut frame = vec![0u8; (W * H * 4) as usize];
    let mut screen = vec![0u8; (W * H * 4) as usize];
    let mut mips = MipCache::default();
    let mut canvas = FramebufferCanvas::new(&mut screen, W * 4, W, H).with_mips(&mut mips);
    let mut step = |i: u32| {
        frame
            .iter_mut()
            .enumerate()
            .for_each(|(k, b)| *b = (k as u32 ^ i) as u8);
        assert!(texture.update_from(W, H, &frame));
        let bitmap = texture.snapshot();
        canvas.draw_bitmap(Rect::new(0.0, 0.0, W as f32, H as f32), &bitmap);
        canvas.draw_bitmap(Rect::new(0.0, 0.0, (W / 4) as f32, (H / 4) as f32), &bitmap);
    };
    (0..3).for_each(&mut step);
    counted(|| (3..frames).for_each(&mut step)).0
}

#[test]
fn soak_texture_ci() {
    assert_eq!(soak(1_800), 0);
}

#[test]
#[ignore = "ten minutes of 30 fps; run with --release -- --ignored"]
fn soak_texture_18000() {
    assert_eq!(soak(18_000), 0);
}

#[cfg(feature = "image-decode")]
#[test]
fn decode_into_same_size_does_not_allocate() {
    use lipos::render::Bitmap;
    let jpeg = include_bytes!("../src/test_assets/noise-256x192.jpg");
    let texture = Texture::new(256, 192);
    Bitmap::decode_into(jpeg, &texture).unwrap();
    let frame_bytes = 256 * 192 * 4;
    let (_, largest) = counted(|| Bitmap::decode_into(jpeg, &texture).unwrap());
    assert!(
        largest < frame_bytes / 4,
        "an image-sized allocation: {largest} bytes"
    );
    assert_eq!(texture.version(), 2);
}

#[test]
fn identity_layer_allocates_nothing() {
    let mut screen = vec![0u8; 64 * 64 * 4];
    let mut canvas = FramebufferCanvas::new(&mut screen, 256, 64, 64);
    let bounds = Rect::new(8.0, 8.0, 32.0, 32.0);
    let styles = [
        LayerStyle::default(),
        LayerStyle {
            opacity: 1.0,
            transform: Affine::translate(4.0, 2.0),
        },
        LayerStyle {
            opacity: 1.0,
            transform: Affine::scale(2.0, 2.0),
        },
    ];
    let (count, _) = counted(|| {
        for style in &styles {
            canvas.paint_layer(bounds, style, &mut |c| {
                c.fill_rect(bounds, Color::rgb(9, 9, 9))
            });
        }
    });
    assert_eq!(count, 0, "a move or an even scale needs no buffer");
}
