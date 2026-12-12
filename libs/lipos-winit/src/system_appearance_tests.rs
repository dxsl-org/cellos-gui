// SPDX-License-Identifier: MIT OR Apache-2.0
use lipos::render::Color;
use lipos::theme::{Contrast, SystemAppearance, SystemPalette};

use super::{is_light, to_appearance, Prefs};

#[test]
fn os_preferences_map_to_the_lipos_appearance() {
    let red = Color::rgb(200, 30, 30);
    let p = Prefs {
        dark: Some(true),
        window_dark: Some(false),
        accent: Some(red),
        high_contrast: true,
        reduced_motion: true,
        text_scale: 1.25,
    };
    assert_eq!(
        to_appearance(&p),
        SystemAppearance::DEFAULT
            .with_palette(SystemPalette::Dark)
            .with_accent(Some(red))
            .with_contrast(Contrast::High)
            .with_reduced_motion(true)
            .with_text_scale(1.25)
    );
}

#[test]
fn the_window_theme_decides_only_when_the_os_scheme_is_unknown() {
    let window_dark = Prefs {
        window_dark: Some(true),
        ..Prefs::NONE
    };
    assert_eq!(to_appearance(&window_dark).palette, SystemPalette::Dark);
    let os_light = Prefs {
        dark: Some(false),
        ..window_dark
    };
    assert_eq!(to_appearance(&os_light).palette, SystemPalette::Light);
    assert_eq!(to_appearance(&Prefs::NONE), SystemAppearance::DEFAULT);
}

#[test]
fn an_out_of_range_os_text_scale_is_clamped() {
    let huge = Prefs {
        text_scale: 3.0,
        ..Prefs::NONE
    };
    assert_eq!(to_appearance(&huge).text_scale, 2.0);
    let broken = Prefs {
        text_scale: f32::NAN,
        ..Prefs::NONE
    };
    assert_eq!(to_appearance(&broken).text_scale, 1.0);
}

#[test]
fn a_light_text_colour_means_a_dark_theme() {
    assert!(is_light(255, 255, 255));
    assert!(!is_light(0, 0, 0));
    // Mid grey sits just under the threshold (8 * 128).
    assert!(!is_light(128, 128, 128));
    assert!(is_light(130, 130, 130));
}
