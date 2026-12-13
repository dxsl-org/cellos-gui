// SPDX-License-Identifier: MIT OR Apache-2.0
//! [`Skin`]: every colour and token of one design theme, and [`Themed`], a
//! skin with its look as a `lipos` theme.

use lipos::render::{BoxShadow, Color};
use lipos::theme::{Backdrop, Elevation, FocusRing, Look, Metrics, Shape, StateLayer, Theme};

/// The colours and tokens of one design theme (one palette of one design).
#[derive(Clone, Copy, Debug)]
pub(crate) struct Skin {
    pub bg: Color,
    pub surface: Color,
    pub border: Color,
    pub text: Color,
    pub text_secondary: Color,
    pub accent: Color,
    pub button: Color,
    pub button_hovered: Color,
    pub button_pressed: Color,
    pub input_bg: Color,
    pub input_focused_bg: Color,
    pub input_focused_border: Color,
    pub track: Color,
    pub selected_bg: Color,
    pub selected_fg: Color,
    pub divider: Color,
    pub link: Color,
    pub dirty: Color,
    pub attention: Color,
    pub error: Color,
    pub success: Color,
    pub shape: Shape,
    pub metrics: Metrics,
    pub state: StateLayer,
    pub focus: FocusRing,
    pub popup_shadow: Option<BoxShadow>,
    pub dialog_shadow: Option<BoxShadow>,
    pub backdrop: Backdrop,
}

/// A design theme: its skin, painted with its look `L`.
pub struct Themed<L> {
    pub(crate) skin: Skin,
    pub(crate) look: L,
}

impl<L: Look + 'static> Theme for Themed<L> {
    fn bg(&self) -> Color {
        self.skin.bg
    }
    fn surface(&self) -> Color {
        self.skin.surface
    }
    fn border(&self) -> Color {
        self.skin.border
    }
    fn text_primary(&self) -> Color {
        self.skin.text
    }
    fn text_secondary(&self) -> Color {
        self.skin.text_secondary
    }
    fn accent(&self) -> Color {
        self.skin.accent
    }
    fn button_normal(&self) -> Color {
        self.skin.button
    }
    fn button_hovered(&self) -> Color {
        self.skin.button_hovered
    }
    fn button_pressed(&self) -> Color {
        self.skin.button_pressed
    }
    fn input_bg(&self) -> Color {
        self.skin.input_bg
    }
    fn input_focused_bg(&self) -> Color {
        self.skin.input_focused_bg
    }
    fn input_focused_border(&self) -> Color {
        self.skin.input_focused_border
    }
    fn progress_fill(&self) -> Color {
        self.skin.accent
    }
    fn slider_track(&self) -> Color {
        self.skin.track
    }
    fn list_selected_bg(&self) -> Color {
        self.skin.selected_bg
    }
    fn list_selected_fg(&self) -> Color {
        self.skin.selected_fg
    }
    fn check_color(&self) -> Color {
        self.skin.accent
    }
    fn divider(&self) -> Color {
        self.skin.divider
    }
    fn shape(&self) -> Shape {
        self.skin.shape
    }
    fn metrics(&self) -> Metrics {
        self.skin.metrics
    }
    fn state_layer(&self) -> StateLayer {
        self.skin.state
    }
    fn focus_ring(&self) -> FocusRing {
        self.skin.focus
    }
    fn elevation(&self, level: Elevation) -> Option<BoxShadow> {
        match level {
            Elevation::Dialog => self.skin.dialog_shadow,
            _ => self.skin.popup_shadow,
        }
    }
    fn window_backdrop(&self) -> Backdrop {
        self.skin.backdrop
    }
    fn badge_dirty(&self) -> Color {
        self.skin.dirty
    }
    fn badge_attention(&self) -> Color {
        self.skin.attention
    }
    fn badge_error(&self) -> Color {
        self.skin.error
    }
    fn badge_success(&self) -> Color {
        self.skin.success
    }
    fn link(&self) -> Color {
        self.skin.link
    }
    fn look(&self) -> &dyn Look {
        &self.look
    }
}

/// `a` mixed toward `b` by `t` (0: `a`, 1: `b`), opaque.
pub(crate) fn mix(a: Color, b: Color, t: f32) -> Color {
    let ch = |x: u8, y: u8| (f32::from(x) + (f32::from(y) - f32::from(x)) * t + 0.5) as u8;
    Color::rgb(ch(a.r(), b.r()), ch(a.g(), b.g()), ch(a.b(), b.b()))
}

/// Black or white, whichever reads better on `bg` (text on an accent fill).
pub(crate) fn on(bg: Color) -> Color {
    let l = 0.2126 * f32::from(bg.r()) + 0.7152 * f32::from(bg.g()) + 0.0722 * f32::from(bg.b());
    if l > 150.0 {
        Color::BLACK
    } else {
        Color::WHITE
    }
}
