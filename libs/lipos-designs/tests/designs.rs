// SPDX-License-Identifier: MIT OR Apache-2.0
//! Every design draws its recorded gallery frames, light and dark: a change
//! to a look or to the widgets under it is caught, looked at (the `gallery`
//! example writes the frames), then re-recorded with `UPDATE_FRAMES=1`.

mod common;

use std::collections::BTreeMap;
use std::path::Path;

use common::gallery::{designs, frames};
use lipos::theme::SystemPalette;

fn fnv(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |h, &b| {
        (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3)
    })
}

#[test]
fn every_design_draws_its_recorded_gallery() {
    let mut seen = BTreeMap::new();
    for (name, design) in designs() {
        for (palette, tag) in [
            (SystemPalette::Light, "light"),
            (SystemPalette::Dark, "dark"),
        ] {
            let shots = frames(design, palette);
            assert_ne!(
                shots[0], shots[1],
                "{name} {tag}: focusing the field changed nothing"
            );
            assert_ne!(
                shots[1], shots[2],
                "{name} {tag}: hovering the button changed nothing"
            );
            assert_ne!(
                shots[2], shots[3],
                "{name} {tag}: pressing the button changed nothing"
            );
            assert_ne!(
                shots[3], shots[4],
                "{name} {tag}: the drop-down did not open"
            );
            for (step, frame) in shots.iter().enumerate() {
                seen.insert(
                    format!("{name}.{tag}.{step}"),
                    format!("{:016x}", fnv(frame)),
                );
            }
        }
    }
    let text: String = seen.iter().map(|(n, h)| format!("{n} {h}\n")).collect();
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/designs.frames");
    if std::env::var_os("UPDATE_FRAMES").is_some() {
        std::fs::write(&path, &text).unwrap();
        return;
    }
    // Only the designs this build has are compared.
    let expected: String = std::fs::read_to_string(&path)
        .unwrap_or_default()
        .lines()
        .filter(|l| {
            designs()
                .iter()
                .any(|(n, _)| l.starts_with(&format!("{n}.")))
        })
        .map(|l| format!("{l}\n"))
        .collect();
    assert!(
        text == expected,
        "design frames changed; look at them, then rerun with UPDATE_FRAMES=1:\n{text}"
    );
}

#[test]
fn designs_map_dark_and_light_and_paper_to_their_themes() {
    for (name, design) in designs() {
        let (light, dark) = (
            design.theme(SystemPalette::Light),
            design.theme(SystemPalette::Dark),
        );
        assert_ne!(light.bg(), dark.bg(), "{name}");
        assert_eq!(
            design.theme(SystemPalette::Paper).bg(),
            light.bg(),
            "{name}: paper is light"
        );
        assert_eq!(design.name().to_lowercase(), name, "{name}");
    }
}

#[cfg(feature = "native")]
#[test]
fn the_native_design_is_one_of_the_designs() {
    let native = lipos_designs::native_design().name().to_lowercase();
    assert!(designs().iter().any(|(n, _)| *n == native), "{native}");
}
