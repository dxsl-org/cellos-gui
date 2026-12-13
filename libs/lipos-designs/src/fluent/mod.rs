// SPDX-License-Identifier: MIT OR Apache-2.0
//! Fluent: a Windows 11 inspired design. 4 px controls with a darker bottom
//! edge, accent-filled marks, an accent bottom line on focused fields, soft
//! popups and a double focus ring over a Mica backdrop.

use lipos::render::Color;
use lipos::theme::{Design, SystemPalette, Theme};

mod look;
mod look_panels;
mod palette;
#[cfg(test)]
mod tests;

pub use palette::{FLUENT_DARK, FLUENT_LIGHT};

/// The Fluent design: [`FLUENT_LIGHT`] and [`FLUENT_DARK`].
#[derive(Clone, Copy, Debug)]
pub struct Fluent;

/// The Fluent design, for `App::set_design`.
pub static FLUENT: Fluent = Fluent;

impl Design for Fluent {
    fn name(&self) -> &'static str {
        "Fluent"
    }

    fn theme(&self, palette: SystemPalette) -> &'static dyn Theme {
        match palette {
            SystemPalette::Dark => &FLUENT_DARK,
            _ => &FLUENT_LIGHT,
        }
    }
}

/// How Fluent paints the controls; the colours it needs beyond the theme's.
#[derive(Clone, Copy, Debug)]
pub struct FluentLook {
    /// The darker bottom edge of a control's stroke ("elevation stroke").
    pub edge_bottom: Color,
    /// A subtle fill: hovered popup rows, off check boxes and switches.
    pub subtle: Color,
    /// The background of the selected popup row.
    pub subtle_selected: Color,
}
