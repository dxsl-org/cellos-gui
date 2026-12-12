// SPDX-License-Identifier: MIT OR Apache-2.0
//! Linux: the appearance the desktop reports through the settings portal.
//! The portal's own keys (`org.freedesktop.appearance`) win over GNOME's
//! older ones they replace, once the desktop has set them.

use lipos::render::Color;
use zbus::Variant;

use crate::portal::{Setting, APPEARANCE, GNOME_INTERFACE};
use crate::system_appearance::Prefs;

const COLOR_SCHEME: &str = "color-scheme";
const ACCENT_COLOR: &str = "accent-color";
const CONTRAST: &str = "contrast";
const REDUCED_MOTION: &str = "reduced-motion";
const ENABLE_ANIMATIONS: &str = "enable-animations";
const GTK_THEME: &str = "gtk-theme";
const TEXT_SCALING: &str = "text-scaling-factor";

/// The settings read at start; each portal key comes before the GNOME key it
/// replaces.
pub(crate) const KEYS: [(&str, &str); 7] = [
    (APPEARANCE, COLOR_SCHEME),
    (APPEARANCE, ACCENT_COLOR),
    (APPEARANCE, CONTRAST),
    (APPEARANCE, REDUCED_MOTION),
    (GNOME_INTERFACE, ENABLE_ANIMATIONS),
    (GNOME_INTERFACE, GTK_THEME),
    (GNOME_INTERFACE, TEXT_SCALING),
];

/// Which replacing portal keys the desktop has set.
#[derive(Debug, Default)]
pub(crate) struct Settings {
    has_reduced_motion: bool,
    has_accent: bool,
    /// Ubuntu 24.04 names its accent only through its Yaru theme.
    ubuntu: bool,
}

impl Settings {
    pub(crate) fn new() -> Self {
        let desktop = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
        Self {
            ubuntu: desktop.split(':').any(|name| name == "ubuntu"),
            ..Self::default()
        }
    }

    /// Fold `settings` into `p`; settings this does not know are ignored.
    pub(crate) fn apply(&mut self, settings: &[Setting], p: &mut Prefs) {
        for (namespace, key, value) in settings {
            self.apply_one(namespace, key, value, p);
        }
    }

    fn apply_one(&mut self, namespace: &str, key: &str, value: &Variant<'_>, p: &mut Prefs) {
        // Spec: unknown values mean "no preference".
        let number = || value.downcast_ref::<u32>().ok();
        match (namespace, key) {
            (APPEARANCE, COLOR_SCHEME) => {
                p.dark = match number() {
                    Some(1) => Some(true),
                    Some(2) => Some(false),
                    _ => None,
                }
            }
            (APPEARANCE, CONTRAST) => p.high_contrast = number() == Some(1),
            (APPEARANCE, REDUCED_MOTION) => {
                self.has_reduced_motion = true;
                p.reduced_motion = number() == Some(1);
            }
            (GNOME_INTERFACE, ENABLE_ANIMATIONS) if !self.has_reduced_motion => {
                p.reduced_motion = value.downcast_ref::<bool>() == Ok(false);
            }
            (APPEARANCE, ACCENT_COLOR) => {
                self.has_accent = true;
                p.accent = accent(value);
            }
            (GNOME_INTERFACE, GTK_THEME) if self.ubuntu && !self.has_accent => {
                p.accent = value.downcast_ref::<&str>().ok().and_then(yaru_accent);
            }
            (GNOME_INTERFACE, TEXT_SCALING) => {
                if let Ok(scale) = value.downcast_ref::<f64>() {
                    p.text_scale = scale as f32;
                }
            }
            _ => {}
        }
    }
}

/// An sRGB `(r, g, b)` in 0..=1; out of range means unset (spec).
fn accent(value: &Variant<'_>) -> Option<Color> {
    let (r, g, b) = value.downcast_ref::<(f64, f64, f64)>().ok()?;
    let channel = |c: f64| (0.0..=1.0).contains(&c).then(|| (c * 255.0).round() as u8);
    Some(Color::rgb(channel(r)?, channel(g)?, channel(b)?))
}

/// The accent of a Yaru theme variant, from Yaru's accent-colors.scss.
fn yaru_accent(theme: &str) -> Option<Color> {
    let rgb = match theme.strip_suffix("-dark").unwrap_or(theme) {
        "Yaru" => 0xE95420,
        "Yaru-prussiangreen" => 0x308280,
        "Yaru-bark" => 0x787859,
        "Yaru-blue" => 0x0073E5,
        "Yaru-wartybrown" => 0xB39169,
        "Yaru-magenta" => 0xB34CB3,
        "Yaru-olive" => 0x4B8501,
        "Yaru-purple" => 0x7764D8,
        "Yaru-sage" => 0x657B69,
        "Yaru-red" => 0xDA3450,
        "Yaru-viridian" => 0x03875B,
        _ => return None,
    };
    let [_, r, g, b] = u32::to_be_bytes(rgb);
    Some(Color::rgb(r, g, b))
}

#[cfg(test)]
#[path = "portal_appearance_tests.rs"]
mod tests;
