// SPDX-License-Identifier: MIT OR Apache-2.0
//! The compositor's session palette, fed into `lipos::theme`.
//!
//! ostd records `APPEARANCE_CHANGED` on every compositor receive path. This
//! crate calls [`sync`] after each of its own receive paths (window
//! lifecycle, managed surface, input) and when a [`crate::Surface`] is made;
//! an app with its own receive loop calls it before reading
//! `lipos::theme::system_serial`.

use display_proto::AppearancePalette;
use lipos::theme::{SystemAppearance, SystemPalette};

/// Copy the palette ostd last recorded into
/// `lipos::theme::set_system_appearance`. The compositor reports only the
/// palette: accent, contrast, motion and text size stay at their defaults.
pub fn sync() {
    let palette = from_appearance(ostd::display::appearance::palette());
    lipos::theme::set_system_appearance(
        &SystemAppearance::DEFAULT.with_palette(palette),
        ostd::display::appearance::serial(),
    );
}

/// The Lipos palette for a compositor chrome palette; every variant maps one to one.
pub const fn from_appearance(palette: AppearancePalette) -> SystemPalette {
    match palette {
        AppearancePalette::Light => SystemPalette::Light,
        AppearancePalette::Dark => SystemPalette::Dark,
        AppearancePalette::Paper => SystemPalette::Paper,
    }
}

/// The compositor chrome palette for a Lipos palette (what the desktop
/// announces). A palette the compositor does not know shows as Light.
pub const fn to_appearance(palette: SystemPalette) -> AppearancePalette {
    match palette {
        SystemPalette::Dark => AppearancePalette::Dark,
        SystemPalette::Paper => AppearancePalette::Paper,
        _ => AppearancePalette::Light,
    }
}

#[cfg(test)]
mod tests {
    use display_proto::{AppearanceChanged, AppearancePalette};
    use lipos::theme::{system_palette, system_serial, SystemPalette};

    #[test]
    fn a_compositor_palette_change_reaches_the_lipos_theme_after_sync() {
        let before = system_serial();
        let frame = AppearanceChanged {
            palette: AppearancePalette::Paper,
            generation: 1,
        };
        assert!(ostd::display::appearance::note_frame(&frame.encode()));
        // Not seen by Lipos until the adapter syncs.
        assert_eq!(system_serial(), before);
        super::sync();
        assert_eq!(system_palette(), SystemPalette::Paper);
        assert_ne!(system_serial(), before);
    }

    #[test]
    fn palette_mapping_round_trips() {
        for p in [
            SystemPalette::Light,
            SystemPalette::Dark,
            SystemPalette::Paper,
        ] {
            assert_eq!(super::from_appearance(super::to_appearance(p)), p);
        }
    }
}
