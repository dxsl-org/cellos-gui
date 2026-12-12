// SPDX-License-Identifier: MIT OR Apache-2.0
use lipos::render::Color;
use zbus::{OwnedVariant, Variant};

use super::{Settings, APPEARANCE, GNOME_INTERFACE};
use crate::portal::Setting;
use crate::system_appearance::Prefs;

fn setting(namespace: &str, key: &str, value: Variant<'static>) -> Setting {
    (
        namespace.into(),
        key.into(),
        OwnedVariant::try_from(value).unwrap(),
    )
}

fn apply(settings: &mut Settings, batch: &[Setting]) -> Prefs {
    let mut p = Prefs::default();
    settings.apply(batch, &mut p);
    p
}

#[test]
fn portal_values_map_to_preferences() {
    let p = apply(
        &mut Settings::default(),
        &[
            setting(APPEARANCE, "color-scheme", Variant::from(1u32)),
            setting(
                APPEARANCE,
                "accent-color",
                Variant::from((1.0f64, 0.2f64, 0.0f64)),
            ),
            setting(APPEARANCE, "contrast", Variant::from(1u32)),
            setting(APPEARANCE, "reduced-motion", Variant::from(1u32)),
            setting(
                GNOME_INTERFACE,
                "text-scaling-factor",
                Variant::from(1.25f64),
            ),
        ],
    );
    assert_eq!(p.dark, Some(true));
    assert_eq!(p.accent, Some(Color::rgb(255, 51, 0)));
    assert!(p.high_contrast);
    assert!(p.reduced_motion);
    assert_eq!(p.text_scale, 1.25);
}

#[test]
fn unknown_or_out_of_range_values_mean_no_preference() {
    let p = apply(
        &mut Settings::default(),
        &[
            setting(APPEARANCE, "color-scheme", Variant::from(7u32)),
            setting(
                APPEARANCE,
                "accent-color",
                Variant::from((-1.0f64, 0.5f64, 0.5f64)),
            ),
            setting(APPEARANCE, "contrast", Variant::from("high")),
        ],
    );
    assert_eq!(p.dark, None);
    assert_eq!(p.accent, None);
    assert!(!p.high_contrast);
}

#[test]
fn gnome_animations_count_only_until_the_portal_key_is_set() {
    let mut settings = Settings::default();
    let off = setting(GNOME_INTERFACE, "enable-animations", Variant::from(false));
    assert!(apply(&mut settings, std::slice::from_ref(&off)).reduced_motion);
    let portal = setting(APPEARANCE, "reduced-motion", Variant::from(0u32));
    assert!(!apply(&mut settings, &[portal, off]).reduced_motion);
}

#[test]
fn ubuntu_reads_its_accent_from_the_yaru_theme_until_the_portal_has_one() {
    let theme = setting(
        GNOME_INTERFACE,
        "gtk-theme",
        Variant::from("Yaru-blue-dark"),
    );
    let mut ubuntu = Settings {
        ubuntu: true,
        ..Settings::default()
    };
    assert_eq!(
        apply(&mut ubuntu, std::slice::from_ref(&theme)).accent,
        Some(Color::rgb(0x00, 0x73, 0xE5))
    );
    assert_eq!(
        apply(&mut Settings::default(), std::slice::from_ref(&theme)).accent,
        None
    );
    let portal = setting(
        APPEARANCE,
        "accent-color",
        Variant::from((0.0f64, 0.0f64, 1.0f64)),
    );
    assert_eq!(
        apply(&mut ubuntu, &[portal, theme]).accent,
        Some(Color::rgb(0, 0, 255))
    );
}
