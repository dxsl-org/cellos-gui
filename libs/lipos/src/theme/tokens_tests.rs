// SPDX-License-Identifier: MIT OR Apache-2.0
//! Themes that change shape, focus or elevation tokens change what widgets draw.

extern crate std;
use alloc::string::String;
use alloc::vec::Vec;

use super::{Elevation, FocusRing, Shape, Theme, LIGHT_THEME};
use crate::canvas::{BoxShadow, Color};
use crate::event::KeyCode;
use crate::prelude::*;
use crate::testing::Harness;
use crate::widgets::{Button, Dropdown, TextEdit};

/// The light theme with some tokens replaced.
#[derive(Clone, Copy)]
struct Tuned {
    shape: Shape,
    ring: Option<FocusRing>,
    shadow: Option<BoxShadow>,
}

impl Tuned {
    const LIGHT: Self = Self {
        shape: Shape::DEFAULT,
        ring: None,
        shadow: None,
    };
}

impl Theme for Tuned {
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
    fn shape(&self) -> Shape {
        self.shape
    }
    fn focus_ring(&self) -> FocusRing {
        self.ring.unwrap_or(FocusRing::new(self.accent()))
    }
    fn elevation(&self, _level: Elevation) -> Option<BoxShadow> {
        self.shadow
    }
}

const SIZE: (u32, u32) = (120, 60);

fn pixel(frame: &[u8], x: u32, y: u32) -> Color {
    let i = ((y * SIZE.0 + x) * 4) as usize;
    Color::bgra(frame[i], frame[i + 1], frame[i + 2], frame[i + 3]).with_alpha(255)
}

fn frame_with(theme: Tuned, root: impl IntoNode, script: impl Fn(&mut Harness)) -> Vec<u8> {
    let mut ui = Harness::new(root, SIZE);
    ui.app().set_theme(theme);
    ui.frame();
    script(&mut ui);
    ui.frame()
}

#[test]
fn a_square_control_shape_fills_the_corner_a_rounded_one_leaves_empty() {
    let draw = |shape| {
        frame_with(
            Tuned {
                shape,
                ..Tuned::LIGHT
            },
            Button::new("OK"),
            |_| {},
        )
    };
    let rounded = draw(Shape::DEFAULT);
    let square = draw(Shape::DEFAULT.with_control_radius(0.0));
    assert_eq!(pixel(&rounded, 0, 0), LIGHT_THEME.bg());
    assert_eq!(pixel(&square, 0, 0), LIGHT_THEME.border());
}

#[test]
fn a_thicker_focus_ring_covers_more_of_the_focused_field() {
    let focused = |ring: FocusRing| {
        let theme = Tuned {
            ring: Some(ring),
            ..Tuned::LIGHT
        };
        frame_with(theme, TextEdit::new(String::new()), |ui| {
            ui.press(KeyCode::Tab)
        })
    };
    let ring = FocusRing::new(Color::rgb(255, 0, 0));
    let thin = focused(ring);
    let thick = focused(ring.with_width(4.0));
    let mid = 12; // inside the field (about 27 px tall)
    assert_eq!(pixel(&thin, 1, mid), ring.color);
    assert_ne!(pixel(&thin, 3, mid), ring.color);
    assert_eq!(pixel(&thick, 3, mid), ring.color);
}

#[test]
fn a_popup_elevation_casts_a_shadow_only_once_the_popup_opens() {
    let shadow = BoxShadow {
        color: Color::rgba(0, 0, 0, 160),
        blur: 8.0,
        offset_x: 0.0,
        offset_y: 4.0,
    };
    let dropdown = || {
        let items = ["One", "Two", "Three"].map(String::from).to_vec();
        crate::column![Dropdown::new(Signal::new(String::from("One")), items)]
    };
    let flat = Tuned::LIGHT;
    let raised = Tuned {
        shadow: Some(shadow),
        ..Tuned::LIGHT
    };
    let closed = |theme| frame_with(theme, dropdown(), |_| {});
    let open = |theme| frame_with(theme, dropdown(), |ui| ui.click(20.0, 10.0));
    assert_eq!(
        closed(flat),
        closed(raised),
        "a closed dropdown has no shadow"
    );
    let (open_flat, open_raised) = (open(flat), open(raised));
    assert_ne!(open_flat, closed(flat), "the click opens the popup");
    assert_ne!(open_flat, open_raised, "the open popup casts the shadow");
}

mod kiosk {
    use alloc::string::String;
    use alloc::vec::Vec;

    use crate::font_context::FontContext;
    use crate::layout::{Constraints, LayoutCx, Size};
    use crate::node::Node;
    use crate::prelude::*;
    use crate::testing::Harness;
    use crate::theme::{KioskTheme, Theme, LIGHT_THEME};
    use crate::widgets::{Button, Checkbox, ListView};

    fn button_height(theme: &dyn Theme) -> f32 {
        let mut button = Button::new("OK");
        let mut fonts = FontContext::default();
        button.layout(
            Constraints::root(Size::new(200.0, 200.0)),
            &mut LayoutCx::with_theme(&mut fonts, theme),
        );
        button.bounds().h
    }

    #[test]
    fn kiosk_buttons_are_touch_sized() {
        assert!(button_height(&KioskTheme) >= 48.0);
        assert!(button_height(&LIGHT_THEME) < 48.0);
    }

    /// Whether a click `y` px below the top of a lone checkbox toggles it.
    fn checkbox_takes_click_at(kiosk: bool, y: f32) -> bool {
        let checked = Signal::new(false);
        let mut ui = Harness::new(
            crate::column![Checkbox::new(checked.clone()).label("On")],
            (200, 120),
        );
        if kiosk {
            ui.app().set_theme(KioskTheme);
        }
        ui.frame();
        ui.click(10.0, y);
        let on = *checked.get();
        on
    }

    #[test]
    fn a_kiosk_checkbox_answers_a_touch_a_desktop_one_misses() {
        assert!(checkbox_takes_click_at(true, 40.0));
        assert!(!checkbox_takes_click_at(false, 40.0));
    }

    #[test]
    fn list_rows_are_hit_at_the_kiosk_row_height() {
        let picked = Signal::new(None);
        let items: Vec<String> = (0..100).map(|i| alloc::format!("Row {i}")).collect();
        let list = ListView::new(items).selected(picked.clone());
        let mut ui = Harness::new(crate::column![list], (200, 300));
        ui.app().set_theme(KioskTheme);
        ui.frame();
        ui.click(20.0, 60.0);
        // 56 px rows: y = 60 is row 1 (28 px rows would make it row 2).
        assert_eq!(*picked.get(), Some(1));
    }
}
