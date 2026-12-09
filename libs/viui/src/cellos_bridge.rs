// SPDX-License-Identifier: MIT
//! Temporary Cellos glue inside the core: `ViSurface` as a [`PixelTarget`] and
//! the compositor's palette fed into [`crate::theme`].
//!
//! viUI standalone plan phase 03 moves both into `viui-cellos` (a newtype
//! around `ViSurface`, because of the orphan rule) and deletes this file.

use display_proto::{AppearancePalette, Rect};
use ostd::display::ViSurface;

use crate::target::{PixelRect, PixelTarget};
use crate::theme::SystemPalette;

impl PixelTarget for ViSurface {
    fn size(&self) -> (u32, u32) {
        (self.width(), self.height())
    }

    fn stride(&self) -> usize {
        ViSurface::stride(self)
    }

    fn pixels_mut(&mut self) -> &mut [u8] {
        ViSurface::pixels_mut(self)
    }

    fn damage(&mut self, rect: PixelRect) {
        ViSurface::damage(
            self,
            Rect {
                x: rect.x,
                y: rect.y,
                w: rect.w,
                h: rect.h,
            },
        );
    }

    fn damage_all(&mut self) {
        ViSurface::damage_all(self);
    }
}

/// Copy the palette ostd last recorded from the compositor into the theme.
pub(crate) fn sync_system_theme() {
    let palette = match ostd::display::appearance::palette() {
        AppearancePalette::Light => SystemPalette::Light,
        AppearancePalette::Dark => SystemPalette::Dark,
        AppearancePalette::Paper => SystemPalette::Paper,
    };
    crate::theme::set_system(palette, ostd::display::appearance::serial());
}
