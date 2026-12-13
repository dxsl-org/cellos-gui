// SPDX-License-Identifier: MIT OR Apache-2.0
//! Shows Lipos's back buffer in the window: [`Present`] is what every
//! presenter does; [`SoftPresenter`] copies through softbuffer (the GPU one
//! is in `present_gpu`).
//!
//! Lipos repaints only dirty regions, so it needs a buffer that keeps the last
//! frame; softbuffer's may not. Lipos therefore draws into its own
//! `BufferTarget`. Only a buffer that holds exactly the previous frame
//! (`Buffer::age() == 1`) gets just the damaged rows; any other age (0 =
//! undefined, 2+ = an older frame, e.g. Wayland double buffering) gets the
//! whole frame. Pixels go out as softbuffer's `0RGB` words.

use std::num::NonZeroU32;
use std::rc::Rc;

use lipos::render::SharedTarget;
use lipos::render::{BufferTarget, PixelRect};
use winit::window::Window;

#[cfg(target_endian = "big")]
compile_error!("lipos-winit converts BGRA bytes as little-endian 0RGB words");

/// Shows the back buffer Lipos draws into. Errors are the window system's
/// or the GPU's, as text.
pub trait Present {
    /// Match the window size. A new size gets a fresh, blank back buffer;
    /// the caller must then have Lipos lay out and repaint everything.
    fn resize(&mut self, width: u32, height: u32) -> bool;

    /// Show what Lipos damaged since the last call (and anything a
    /// presenter still owes the window); nothing (no work at all) when
    /// there is none. `true` when a frame went to the screen.
    fn present(&mut self) -> Result<bool, String>;

    /// Show the whole back buffer again (the window system lost the
    /// contents, e.g. an X11 expose), plus anything damaged meanwhile.
    /// `true` when a frame went to the screen.
    fn present_all(&mut self) -> Result<bool, String>;

    /// Whether this presenter can show a `width` × `height` window (a GPU
    /// texture has a maximum size).
    fn fits(&self, _width: u32, _height: u32) -> bool {
        true
    }
}

pub struct SoftPresenter {
    surface: softbuffer::Surface<Rc<Window>, Rc<Window>>,
    back: SharedTarget<BufferTarget>,
    size: (u32, u32),
}

impl SoftPresenter {
    pub fn new(
        window: Rc<Window>,
        back: SharedTarget<BufferTarget>,
    ) -> Result<Self, softbuffer::SoftBufferError> {
        let context = softbuffer::Context::new(window.clone())?;
        let surface = softbuffer::Surface::new(&context, window)?;
        Ok(Self {
            surface,
            back,
            size: (0, 0),
        })
    }

    /// Copy `damage` (all of the frame for `None`, or when the buffer is not
    /// the one shown last) to the window and show it.
    fn copy_out(
        &mut self,
        damage: Option<&[PixelRect]>,
    ) -> Result<(), softbuffer::SoftBufferError> {
        let (width, height) = self.size;
        let (Some(w), Some(h)) = (NonZeroU32::new(width), NonZeroU32::new(height)) else {
            return Ok(());
        };
        // Only when a commit follows: on Wayland it asks for a frame
        // callback, and one asked for without a commit stops every redraw.
        self.surface.window().pre_present_notify();
        self.surface.resize(w, h)?;
        let mut buffer = self.surface.buffer_mut()?;
        let full = PixelRect {
            x: 0,
            y: 0,
            w: width,
            h: height,
        };
        let rects = match damage {
            Some(rects) if buffer.age() == 1 => rects,
            _ => core::slice::from_ref(&full),
        };
        let back = self.back.borrow();
        let mut shown = Vec::with_capacity(rects.len());
        for &rect in rects {
            copy_rect(back.pixels(), &mut buffer, width, rect);
            shown.push(softbuffer::Rect {
                x: rect.x.max(0) as u32,
                y: rect.y.max(0) as u32,
                width: NonZeroU32::new(rect.w).unwrap_or(w),
                height: NonZeroU32::new(rect.h).unwrap_or(h),
            });
        }
        drop(back);
        buffer.present_with_damage(&shown)
    }
}

impl Present for SoftPresenter {
    fn resize(&mut self, width: u32, height: u32) -> bool {
        resize_back(&self.back, &mut self.size, width, height)
    }

    fn present(&mut self) -> Result<bool, String> {
        let rects = self.back.borrow_mut().take_damage_rects();
        if rects.is_empty() {
            return Ok(false);
        }
        self.copy_out(Some(&rects)).map_err(|e| e.to_string())?;
        Ok(true)
    }

    fn present_all(&mut self) -> Result<bool, String> {
        self.back.borrow_mut().take_damage();
        self.copy_out(None).map_err(|e| e.to_string())?;
        Ok(true)
    }
}

/// [`Present::resize`] for any presenter: `size` becomes the window's (at
/// least 1 × 1), with a fresh back buffer when it changed.
pub fn resize_back(
    back: &SharedTarget<BufferTarget>,
    size: &mut (u32, u32),
    width: u32,
    height: u32,
) -> bool {
    let new = (width.max(1), height.max(1));
    if new == *size {
        return false;
    }
    *size = new;
    *back.borrow_mut() = BufferTarget::new(new.0, new.1);
    true
}

/// Copy `rect` (clipped to the frame) from packed BGRA8888 `src` into `0RGB`
/// words in `dst`; both are `width` pixels wide.
pub fn copy_rect(src: &[u8], dst: &mut [u32], width: u32, rect: PixelRect) {
    let width = width as usize;
    let height = dst.len() / width.max(1);
    let span = |start: i32, len: u32, end: usize| {
        let clamp = |v: i64| v.clamp(0, end as i64) as usize;
        (
            clamp(i64::from(start)),
            clamp(i64::from(start) + i64::from(len)),
        )
    };
    let (x0, x1) = span(rect.x, rect.w, width);
    let (y0, y1) = span(rect.y, rect.h, height);
    for y in y0..y1 {
        let row = y * width;
        let from = &src[(row + x0) * 4..(row + x1) * 4];
        for (out, px) in dst[row + x0..row + x1]
            .iter_mut()
            .zip(from.as_chunks::<4>().0)
        {
            *out = u32::from_le_bytes([px[0], px[1], px[2], 0]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bgra_bytes_become_0rgb_words_inside_the_rect_only() {
        // 2x2 frame: B,G,R,A per pixel.
        let src = [
            1, 2, 3, 255, 4, 5, 6, 255, //
            7, 8, 9, 255, 10, 11, 12, 255,
        ];
        let mut dst = [0xDEAD_BEEF_u32; 4];
        copy_rect(
            &src,
            &mut dst,
            2,
            PixelRect {
                x: 1,
                y: 0,
                w: 5,
                h: 9,
            },
        );
        assert_eq!(dst, [0xDEAD_BEEF, 0x0006_0504, 0xDEAD_BEEF, 0x000C_0B0A]);
    }

    #[test]
    fn negative_or_empty_rects_copy_nothing_out_of_bounds() {
        let src = [9u8; 16];
        let mut dst = [0u32; 4];
        copy_rect(
            &src,
            &mut dst,
            2,
            PixelRect {
                x: -5,
                y: -5,
                w: 0,
                h: 3,
            },
        );
        assert_eq!(dst, [0; 4]);
        copy_rect(
            &src,
            &mut dst,
            2,
            PixelRect {
                x: 7,
                y: 7,
                w: 2,
                h: 2,
            },
        );
        assert_eq!(dst, [0; 4]);
        // Partly off the left edge: only the visible column is copied.
        copy_rect(
            &src,
            &mut dst,
            2,
            PixelRect {
                x: -1,
                y: 0,
                w: 2,
                h: 1,
            },
        );
        assert_eq!(dst, [0x0009_0909, 0, 0, 0]);
    }
}
