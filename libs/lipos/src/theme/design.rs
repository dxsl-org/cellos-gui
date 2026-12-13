// SPDX-License-Identifier: MIT OR Apache-2.0
//! [`Design`]: a design system, a family of themes sharing one look, with a
//! theme per palette so it follows light and dark mode.

use super::{SystemPalette, Theme};

/// A design system (Fluent, Material, …): an app picks one with
/// `App::set_design` and keeps following the system palette, accent and
/// contrast in that design's colours and [`Look`](super::Look).
pub trait Design: Sync {
    /// A short name for menus and logs ("Fluent").
    fn name(&self) -> &'static str;

    /// The design's theme for `palette`. A design without a paper variant
    /// returns its light theme for [`SystemPalette::Paper`].
    fn theme(&self, palette: SystemPalette) -> &'static dyn Theme;
}
