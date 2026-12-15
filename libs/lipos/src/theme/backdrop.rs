// SPDX-License-Identifier: MIT OR Apache-2.0
//! [`Backdrop`]: the window material a theme asks for (Mica, Acrylic,
//! vibrancy). Lipos fills the window with the solid colour each system uses
//! when the material is off; an adapter that can show the live material
//! (lipos-winit on Windows 11) lets the system draw it wherever a frame
//! still has exactly that colour ([`App::window_backdrop`](crate::App::window_backdrop)).

use super::appearance::luminance;
use super::Theme;
use crate::canvas::Color;

/// The window background material a theme asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub enum Backdrop {
    /// The theme's own `bg()`.
    #[default]
    None,
    /// Windows 11 Mica (the desktop wallpaper, tinted and blurred).
    Mica,
    /// Windows Acrylic (what lies behind the window, blurred).
    Acrylic,
    /// macOS window vibrancy.
    Vibrancy,
}

impl Backdrop {
    /// The solid colour shown for this material: the system's own fallback
    /// on a light or dark palette, or `bg` for [`Backdrop::None`].
    pub fn solid(self, bg: Color) -> Color {
        let dark = luminance(bg) < 0.5;
        let pick = |light: u32, dark_rgb: u32| {
            let c = if dark { dark_rgb } else { light };
            Color::rgb((c >> 16) as u8, (c >> 8) as u8, c as u8)
        };
        match self {
            Self::None => bg,
            Self::Mica => pick(0xF3F3F3, 0x202020),
            Self::Acrylic => pick(0xFCFCFC, 0x2C2C2C),
            Self::Vibrancy => pick(0xECECEC, 0x1E1E1E),
        }
    }
}

/// What fills the window behind every widget under `theme`.
pub(crate) fn window_fill(theme: &dyn Theme) -> Color {
    theme.window_backdrop().solid(theme.bg()).with_alpha(255)
}

#[cfg(test)]
mod tests {
    use super::Backdrop;
    use crate::canvas::Color;

    #[test]
    fn each_material_falls_back_to_its_systems_solid_colour() {
        let (light, dark) = (Color::rgb(245, 245, 248), Color::rgb(18, 18, 24));
        assert_eq!(Backdrop::None.solid(light), light);
        assert_eq!(Backdrop::Mica.solid(light), Color::rgb(0xF3, 0xF3, 0xF3));
        assert_eq!(Backdrop::Mica.solid(dark), Color::rgb(0x20, 0x20, 0x20));
        assert_eq!(Backdrop::Vibrancy.solid(dark), Color::rgb(0x1E, 0x1E, 0x1E));
    }
}
