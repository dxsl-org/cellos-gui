// SPDX-License-Identifier: MIT OR Apache-2.0
//! Cellos's look: every Lipos app on Cellos draws in Cellos's own design
//! (`lipos_designs::CELLOS`) unless it picks another.
//!
//! [`ManagedSurfaceApp`](crate::managed_surface::ManagedSurfaceApp) applies it
//! to the apps it drives; apps that draw their own pixels take their colours
//! from [`theme`].

use lipos::theme::{system_palette, Design, SystemTheme};

/// The design Cellos apps draw in.
pub fn design() -> &'static dyn Design {
    &lipos_designs::CELLOS
}

/// The session palette in Cellos's design, with the system accent and
/// contrast: the colours for an app that paints its own surface.
pub fn theme() -> SystemTheme {
    system_palette().design_theme(design())
}

#[cfg(test)]
mod tests {
    use lipos::theme::{Design, SystemPalette, Theme};

    #[test]
    fn cellos_draws_in_the_cellos_design_in_the_session_palette() {
        assert_eq!(super::design().name(), "Cellos");
        let theme = super::theme();
        let expected = lipos_designs::CELLOS.theme(lipos::theme::system_palette());
        assert_eq!(theme.bg(), expected.bg());
        assert_ne!(
            lipos_designs::CELLOS.theme(SystemPalette::Light).bg(),
            SystemPalette::Light.theme().bg(),
            "not the basic look"
        );
    }
}
