// SPDX-License-Identifier: MIT OR Apache-2.0
//! A theme's field sizes reach text fields and drop-downs, and a focus ring
//! drawn outside its widget leaves nothing behind when focus moves.

use alloc::string::String;
use alloc::vec::Vec;

use super::{FocusRing, KioskTheme, Theme, LIGHT_THEME};
use crate::canvas::Color;
use crate::event::KeyCode;
use crate::font_context::FontContext;
use crate::layout::{Constraints, LayoutCx, Size};
use crate::node::Node;
use crate::prelude::*;
use crate::testing::Harness;
use crate::widgets::{Button, Dropdown, TextEdit};

fn laid_out_height(node: &mut dyn Node, theme: &dyn Theme) -> f32 {
    let mut fonts = FontContext::default();
    let c = Constraints::root(Size::new(300.0, 300.0));
    node.layout(c, &mut LayoutCx::with_theme(&mut fonts, theme));
    node.bounds().h
}

#[test]
fn kiosk_fields_and_drop_downs_are_touch_sized() {
    let field = || TextEdit::new(String::from("Text"));
    let pick = || {
        Dropdown::new(
            Signal::new(String::from("A")),
            alloc::vec![String::from("A")],
        )
    };
    assert!(laid_out_height(&mut field(), &KioskTheme) >= 48.0);
    assert!(laid_out_height(&mut pick(), &KioskTheme) >= 48.0);
    assert!(laid_out_height(&mut field(), &LIGHT_THEME) < 48.0);
    assert_eq!(
        laid_out_height(&mut pick(), &LIGHT_THEME),
        36.0,
        "the basic drop-down"
    );
}

#[test]
fn a_click_in_a_tall_field_puts_the_caret_where_it_lands() {
    let text = Signal::new(String::from("WWWW"));
    let mut ui = Harness::new(crate::column![TextEdit::new(text.clone())], (300, 100));
    ui.app().set_theme(KioskTheme);
    ui.frame();
    let w = FontContext::default().measure("WW");
    // The text sits in the middle of the 48 px field: click on it there.
    ui.click(4.0 + w, 24.0);
    ui.type_text("x");
    assert_eq!(*text.get(), "WWxWW");
}

/// The light theme with a wide ring drawn well outside its widget.
struct WideRing;

impl Theme for WideRing {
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
    fn focus_ring(&self) -> FocusRing {
        FocusRing::new(Color::rgb(200, 0, 0))
            .with_width(3.0)
            .with_offset(4.0)
    }
}

fn two_buttons() -> impl IntoNode {
    crate::column![Button::new("One"), Button::new("Two")].gap(16.0)
}

#[test]
fn moving_focus_repaints_all_of_a_ring_drawn_outside_its_widget() {
    // Painted frame by frame, focus moving from the first button to the second…
    let mut stepped = Harness::new(two_buttons(), (160, 120));
    stepped.app().set_theme(WideRing);
    stepped.frame();
    stepped.press(KeyCode::Tab);
    stepped.frame();
    stepped.press(KeyCode::Tab);
    let stepped: Vec<u8> = stepped.frame();
    // …matches the same state painted in one go: no ring left on the first.
    let mut fresh = Harness::new(two_buttons(), (160, 120));
    fresh.app().set_theme(WideRing);
    fresh.press(KeyCode::Tab);
    fresh.press(KeyCode::Tab);
    assert!(stepped == fresh.frame(), "a piece of the old ring stayed");
}
