// SPDX-License-Identifier: MIT OR Apache-2.0
//! A Cellos compositor surface that Lipos can draw into.

use core::ops::{Deref, DerefMut};

use display_proto::Rect;
use lipos::render::{PixelRect, PixelTarget};
use ostd::display::ViSurface;

/// A [`ViSurface`] as a [`PixelTarget`].
///
/// A newtype because neither the trait nor `ViSurface` belongs to this crate.
/// Derefs to the `ViSurface`, so window calls (`move_to`, `raise`,
/// `set_title`, `set_icon`, `apply_configure`, ...) work unchanged.
pub struct Surface(ViSurface);

impl Surface {
    /// Wrap `surface`; also picks up the palette the compositor last announced.
    pub fn new(surface: ViSurface) -> Self {
        crate::appearance::sync();
        Self(surface)
    }

    /// Unwrap, e.g. to [`ViSurface::destroy`] it.
    pub fn into_inner(self) -> ViSurface {
        self.0
    }
}

impl From<ViSurface> for Surface {
    fn from(surface: ViSurface) -> Self {
        Self::new(surface)
    }
}

impl Deref for Surface {
    type Target = ViSurface;

    fn deref(&self) -> &ViSurface {
        &self.0
    }
}

impl DerefMut for Surface {
    fn deref_mut(&mut self) -> &mut ViSurface {
        &mut self.0
    }
}

impl PixelTarget for Surface {
    fn size(&self) -> (u32, u32) {
        (self.0.width(), self.0.height())
    }

    fn stride(&self) -> usize {
        self.0.stride()
    }

    fn pixels_mut(&mut self) -> &mut [u8] {
        self.0.pixels_mut()
    }

    fn damage(&mut self, rect: PixelRect) {
        self.0.damage(Rect {
            x: rect.x,
            y: rect.y,
            w: rect.w,
            h: rect.h,
        });
    }

    fn damage_all(&mut self) {
        self.0.damage_all();
    }
}
