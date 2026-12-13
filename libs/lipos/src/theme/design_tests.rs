// SPDX-License-Identifier: MIT OR Apache-2.0
//! A design's look paints the controls, and an app set to a design follows
//! the palette in that design's themes.

use super::{Design, Look, SystemPalette, Theme, LIGHT_THEME};
use crate::canvas::Color;
use crate::layout::Rect;
use crate::node::RenderCtx;
use crate::prelude::*;
use crate::testing::Harness;
use crate::widgets::Button;

const SIZE: (u32, u32) = (120, 60);
const RED: Color = Color::rgb(220, 20, 20);

/// A theme with its own window colour whose look fills buttons with `button`.
struct Plain {
    bg: Color,
    button: Color,
}

impl Look for Plain {
    fn button(&self, cx: &mut RenderCtx<'_>, b: Rect, _hovered: bool, _pressed: bool) -> Color {
        cx.canvas.fill_rect(b, self.button);
        Color::WHITE
    }
}

impl Theme for Plain {
    fn bg(&self) -> Color {
        self.bg
    }
    fn surface(&self) -> Color {
        LIGHT_THEME.surface()
    }
    fn border(&self) -> Color {
        LIGHT_THEME.border()
    }
    fn text_primary(&self) -> Color {
        LIGHT_THEME.text_primary()
    }
    fn text_secondary(&self) -> Color {
        LIGHT_THEME.text_secondary()
    }
    fn accent(&self) -> Color {
        LIGHT_THEME.accent()
    }
    fn button_normal(&self) -> Color {
        LIGHT_THEME.button_normal()
    }
    fn button_hovered(&self) -> Color {
        LIGHT_THEME.button_hovered()
    }
    fn button_pressed(&self) -> Color {
        LIGHT_THEME.button_pressed()
    }
    fn input_bg(&self) -> Color {
        LIGHT_THEME.input_bg()
    }
    fn input_focused_bg(&self) -> Color {
        LIGHT_THEME.input_focused_bg()
    }
    fn input_focused_border(&self) -> Color {
        LIGHT_THEME.input_focused_border()
    }
    fn look(&self) -> &dyn Look {
        self
    }
}

static DAY: Plain = Plain {
    bg: Color::rgb(250, 240, 200),
    button: RED,
};
static NIGHT: Plain = Plain {
    bg: Color::rgb(10, 20, 60),
    button: Color::rgb(20, 160, 60),
};

struct Toy;

impl Design for Toy {
    fn name(&self) -> &'static str {
        "Toy"
    }
    fn theme(&self, palette: SystemPalette) -> &'static dyn Theme {
        match palette {
            SystemPalette::Dark => &NIGHT,
            _ => &DAY,
        }
    }
}

static TOY: Toy = Toy;

/// The pixel at (x, y) of a BGRA frame, as a colour.
fn at(frame: &[u8], x: u32, y: u32) -> Color {
    let o = ((y * SIZE.0 + x) * 4) as usize;
    Color::rgb(frame[o + 2], frame[o + 1], frame[o])
}

fn harness() -> Harness {
    Harness::new(Button::new("Go"), SIZE)
}

#[test]
fn a_design_paints_its_window_and_buttons_through_its_look() {
    let mut h = harness();
    let basic = h.frame();
    h.app().set_design(&TOY);
    let toy = h.frame();
    assert_ne!(basic, toy);
    assert_eq!(at(&toy, 2, 2), RED, "the look filled the button");
    assert_eq!(at(&toy, 110, 50), DAY.bg, "the design's window colour");
    assert_eq!(h.app().design().map(|d| d.name()), Some("Toy"));
}

#[test]
fn a_design_follows_the_app_palette_in_its_own_themes() {
    let dark = Signal::new(false);
    let mut h = harness();
    h.app().set_design(&TOY);
    h.app().follow_palette(dark.map(|d| {
        if *d {
            SystemPalette::Dark
        } else {
            SystemPalette::Light
        }
    }));
    assert_eq!(at(&h.frame(), 110, 50), DAY.bg);
    dark.set(true);
    let night = h.frame();
    assert_eq!(at(&night, 110, 50), NIGHT.bg);
    assert_eq!(at(&night, 2, 2), NIGHT.button);
}

#[test]
fn an_app_theme_wins_and_returning_to_the_system_theme_keeps_the_design() {
    let mut h = harness();
    h.app().set_design(&TOY);
    h.app().set_theme(Plain {
        bg: Color::BLACK,
        button: Color::WHITE,
    });
    assert_eq!(at(&h.frame(), 110, 50), Color::BLACK);
    h.app().follow_system_theme();
    assert_eq!(at(&h.frame(), 110, 50), DAY.bg);
}

#[test]
fn the_basic_look_is_the_default() {
    struct Bare;
    impl Look for Bare {}
    // A look that overrides nothing paints like the built-in themes.
    let mut a = Harness::new(Button::new("Go"), SIZE);
    let mut b = Harness::new(Button::new("Go"), SIZE);
    b.app().set_theme(LookOnly(&Bare));
    assert_eq!(a.frame(), b.frame());
}

/// The light theme with another look.
struct LookOnly(&'static dyn Look);

impl Theme for LookOnly {
    fn bg(&self) -> Color {
        LIGHT_THEME.bg()
    }
    fn surface(&self) -> Color {
        LIGHT_THEME.surface()
    }
    fn border(&self) -> Color {
        LIGHT_THEME.border()
    }
    fn text_primary(&self) -> Color {
        LIGHT_THEME.text_primary()
    }
    fn text_secondary(&self) -> Color {
        LIGHT_THEME.text_secondary()
    }
    fn accent(&self) -> Color {
        LIGHT_THEME.accent()
    }
    fn button_normal(&self) -> Color {
        LIGHT_THEME.button_normal()
    }
    fn button_hovered(&self) -> Color {
        LIGHT_THEME.button_hovered()
    }
    fn button_pressed(&self) -> Color {
        LIGHT_THEME.button_pressed()
    }
    fn input_bg(&self) -> Color {
        LIGHT_THEME.input_bg()
    }
    fn input_focused_bg(&self) -> Color {
        LIGHT_THEME.input_focused_bg()
    }
    fn input_focused_border(&self) -> Color {
        LIGHT_THEME.input_focused_border()
    }
    fn look(&self) -> &dyn Look {
        self.0
    }
}

#[test]
fn a_followed_design_switches_from_ui_code() {
    let chosen: Signal<&'static dyn Design> = Signal::new(&TOY);
    let mut h = harness();
    h.app().follow_design(&chosen);
    assert_eq!(at(&h.frame(), 2, 2), RED);
    chosen.set(&OTHER);
    assert_eq!(
        at(&h.frame(), 110, 50),
        NIGHT.bg,
        "repainted in the new design"
    );
}

/// A design that is always night.
struct Night;

impl Design for Night {
    fn name(&self) -> &'static str {
        "Night"
    }
    fn theme(&self, _palette: SystemPalette) -> &'static dyn Theme {
        &NIGHT
    }
}

static OTHER: Night = Night;
