// SPDX-License-Identifier: MIT OR Apache-2.0
//! Cupertino: a macOS inspired design. Compact controls with soft depth (a
//! hairline edge and a 1 px shadow), accent-filled marks, pill switches with
//! a white knob, pop-up buttons with an accent stepper, segmented tabs,
//! overlay scroll bars and a blue focus glow over a vibrancy backdrop.

use lipos::render::{BoxShadow, Color};
use lipos::theme::{Design, SystemPalette, Theme};

use crate::skin::Themed;

mod look;
mod look_marks;
mod look_panels;
mod palette;
#[cfg(test)]
mod tests;

pub use palette::{CUPERTINO_DARK, CUPERTINO_LIGHT};

/// The Cupertino design: [`CUPERTINO_LIGHT`] and [`CUPERTINO_DARK`].
#[derive(Clone, Copy, Debug)]
pub struct Cupertino;

/// The Cupertino design, for `App::set_design`.
pub static CUPERTINO: Cupertino = Cupertino;

impl Design for Cupertino {
    fn name(&self) -> &'static str {
        "Cupertino"
    }

    fn theme(&self, palette: SystemPalette) -> &'static dyn Theme {
        match palette {
            SystemPalette::Dark => &CUPERTINO_DARK,
            _ => &CUPERTINO_LIGHT,
        }
    }
}

/// How Cupertino paints the controls; the colours it needs beyond the theme's.
#[derive(Clone, Copy, Debug)]
pub struct CupertinoLook {
    /// The soft shadow under buttons, fields and marks.
    pub control_shadow: BoxShadow,
    /// The shadow under switch knobs and slider thumbs.
    pub knob_shadow: BoxShadow,
    /// Switch knobs and slider thumbs.
    pub knob: Color,
    /// A slider thumb while dragged.
    pub knob_pressed: Color,
    /// The track of a switch that is off.
    pub switch_off: Color,
    /// The container behind segmented tabs.
    pub segment: Color,
    /// The selected segment.
    pub segment_selected: Color,
    /// The overlay scroll bar's thumb.
    pub scroll_thumb: Color,
    /// The focus glow's opacity when the system accent replaced the ring's
    /// translucent colour with an opaque one.
    pub glow: u8,
}

/// The theme type of every Cupertino theme.
pub type CupertinoTheme = Themed<CupertinoLook>;
