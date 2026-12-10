// SPDX-License-Identifier: MIT
//! The compositor's session palette, fed into `viui::theme`.
//!
//! ostd records `APPEARANCE_CHANGED` on every compositor receive path. This
//! crate calls [`sync`] after each of its own receive paths (window
//! lifecycle, managed surface, input) and when a [`crate::Surface`] is made;
//! an app with its own receive loop calls it before reading
//! `viui::theme::system_serial`.

use display_proto::AppearancePalette;
use viui::theme::SystemPalette;

/// Copy the palette ostd last recorded into `viui::theme::set_system`.
pub fn sync() {
    viui::theme::set_system(
        from_appearance(ostd::display::appearance::palette()),
        ostd::display::appearance::serial(),
    );
}

pub const fn from_appearance(palette: AppearancePalette) -> SystemPalette {
    match palette {
        AppearancePalette::Light => SystemPalette::Light,
        AppearancePalette::Dark => SystemPalette::Dark,
        AppearancePalette::Paper => SystemPalette::Paper,
    }
}

/// The compositor chrome palette for a viUI palette (what the desktop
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
    use viui::theme::{system_palette, system_serial, SystemPalette};

    #[test]
    fn a_compositor_palette_change_reaches_the_viui_theme_after_sync() {
        let before = system_serial();
        let frame = AppearanceChanged {
            palette: AppearancePalette::Paper,
            generation: 1,
        };
        assert!(ostd::display::appearance::note_frame(&frame.encode()));
        // Not seen by viUI until the adapter syncs.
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
