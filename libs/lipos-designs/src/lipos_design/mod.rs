// SPDX-License-Identifier: MIT OR Apache-2.0
//! Lipos: the house style of Lipos and Cellos. Quiet, precise and dark-first,
//! inspired by Linear: hairline borders, tight spacing, an indigo accent.

use lipos::render::Color;
use lipos::theme::{Design, SystemPalette, Theme};

mod look;
mod look_panels;
mod palette;
#[cfg(test)]
mod tests;

pub use palette::{LIPOS_DARK, LIPOS_LIGHT};

/// The Lipos design: [`LIPOS_LIGHT`] and [`LIPOS_DARK`].
#[derive(Clone, Copy, Debug)]
pub struct Lipos;

/// The Lipos design, for an app's `set_design`.
pub static LIPOS: Lipos = Lipos;

impl Design for Lipos {
    fn name(&self) -> &'static str {
        "Lipos"
    }

    fn theme(&self, palette: SystemPalette) -> &'static dyn Theme {
        match palette {
            SystemPalette::Dark => &LIPOS_DARK,
            _ => &LIPOS_LIGHT,
        }
    }
}

/// The Lipos look: colours its controls need beyond the theme's.
#[derive(Clone, Copy, Debug)]
pub struct LiposLook {
    /// Text and marks on an accent fill.
    pub on_accent: Color,
    /// Raised fill of indicators and popups.
    pub raised: Color,
    /// Raised fill under the pointer (and the selected tab pill).
    pub raised_hovered: Color,
    /// Border under the pointer, and of empty indicators.
    pub border_hovered: Color,
    /// Inner top highlight of raised controls (transparent: none).
    pub highlight: Color,
    /// Hovered popup row fill.
    pub row_hovered: Color,
    /// Slider knob.
    pub knob: Color,
    /// Scroll thumb.
    pub thumb: Color,
}
