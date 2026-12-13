// SPDX-License-Identifier: MIT OR Apache-2.0
//! Classic: the grey 3D desktop. Square corners, 2 px raised and sunken
//! bevels in crisp pixel lines, white wells, navy selection, dotted focus.

use lipos::render::Color;
use lipos::theme::{Design, SystemPalette, Theme};

use crate::skin::Themed;

mod bevel;
mod look;
mod palette;
mod panels;
#[cfg(test)]
mod tests;

/// The classic desktop design: grey 3D bevels and square corners.
pub struct Classic;

/// The classic desktop design.
pub static CLASSIC: Classic = Classic;

/// Classic in its light palette: #C0C0C0 face, white wells, navy selection.
pub static CLASSIC_LIGHT: Themed<ClassicLook> = Themed {
    skin: palette::LIGHT_SKIN,
    look: palette::LIGHT_LOOK,
};

/// Classic in a dark palette: #3C3C3C face, near-black wells, blue selection.
pub static CLASSIC_DARK: Themed<ClassicLook> = Themed {
    skin: palette::DARK_SKIN,
    look: palette::DARK_LOOK,
};

impl Design for Classic {
    fn name(&self) -> &'static str {
        "Classic"
    }

    fn theme(&self, palette: SystemPalette) -> &'static dyn Theme {
        match palette {
            SystemPalette::Dark => &CLASSIC_DARK,
            _ => &CLASSIC_LIGHT,
        }
    }
}

/// The classic look: the four bevel shades every raised and sunken edge is
/// drawn with, beyond the theme's face, well and text colours.
#[derive(Clone, Copy, Debug)]
pub struct ClassicLook {
    /// The outer top-left edge of raised parts (white in the light palette).
    pub highlight: Color,
    /// The inner top-left edge of raised parts.
    pub light: Color,
    /// The inner bottom-right edge of raised parts.
    pub shadow: Color,
    /// The outer bottom-right edge of raised parts (black in the light palette).
    pub dark_shadow: Color,
    /// A scroll bar's track and an off switch's trough.
    pub trough: Color,
}
