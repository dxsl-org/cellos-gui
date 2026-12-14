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

    /// Whether the system's accent colour replaces the design's (default
    /// yes). A design whose colours all derive from one seed (Material) says
    /// no: its accent alone in the user's colour would clash with the rest.
    /// High contrast still applies either way.
    fn follows_system_accent(&self) -> bool {
        true
    }
}
