// SPDX-License-Identifier: MIT OR Apache-2.0
//! A design can keep its own accent when the system reports one. The system
//! appearance is process-wide, so this runs in its own test binary.

use lipos::render::Color;
use lipos::theme::{
    set_system_appearance, system_serial, Design, SystemAppearance, SystemPalette, Theme,
};

/// The basic themes, following the system accent or not.
struct Basic {
    follows: bool,
}

impl Design for Basic {
    fn name(&self) -> &'static str {
        "Basic"
    }
    fn theme(&self, palette: SystemPalette) -> &'static dyn Theme {
        palette.theme()
    }
    fn follows_system_accent(&self) -> bool {
        self.follows
    }
}

static FOLLOWS: Basic = Basic { follows: true };
static SEEDED: Basic = Basic { follows: false };

#[test]
fn a_seeded_design_keeps_its_accent_and_link() {
    let teal = Color::rgb(0, 95, 95);
    let appearance = SystemAppearance::DEFAULT.with_accent(Some(teal));
    set_system_appearance(&appearance, system_serial().wrapping_add(1));
    let own = SystemPalette::Light.theme();

    let follows = SystemPalette::Light.design_theme(&FOLLOWS);
    assert_eq!(follows.accent(), teal);
    assert_eq!(follows.link(), teal);

    let seeded = SystemPalette::Light.design_theme(&SEEDED);
    assert_eq!(seeded.accent(), own.accent());
    assert_eq!(seeded.link(), own.link());
    assert_eq!(seeded.focus_ring().color, own.focus_ring().color);
    assert_eq!(seeded.progress_fill(), own.progress_fill());
}
