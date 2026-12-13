// SPDX-License-Identifier: MIT OR Apache-2.0
//! The Cupertino light and dark skins.

use lipos::render::{BoxShadow, Color};
use lipos::theme::{Backdrop, FocusRing, Metrics, Shape, StateLayer};

use super::{CupertinoLook, CupertinoTheme};
use crate::skin::{Skin, Themed};

const SHAPE: Shape = Shape::DEFAULT
    .with_control_radius(6.0)
    .with_panel_radius(8.0)
    .with_border_width(1.0);

const METRICS: Metrics = Metrics::DEFAULT
    .with_control_pad(10.0, 3.0)
    .with_control_min_height(24.0)
    .with_row_height(24.0)
    .with_indicator(14.0, 2.0)
    .with_label_gap(6.0)
    .with_slider(4.0, 10.0)
    .with_scrollbar(7.0, 24.0)
    .with_rows(24.0, 24.0, 5.0)
    .with_field(24.0, 3.0);

const STATE: StateLayer = StateLayer::DEFAULT.with_hover(12).with_pressed(28);

/// The accent glow: 3 px of translucent accent, hugging the control from outside
/// (the look draws it outside the bounds, `offset` px away).
const fn focus(glow: Color) -> FocusRing {
    FocusRing::new(glow)
        .with_width(3.0)
        .with_offset(0.0)
        .with_follows_shape(true)
}

const fn shadow(alpha: u8, blur: f32, offset_y: f32) -> BoxShadow {
    BoxShadow {
        color: Color::rgba(0, 0, 0, alpha),
        blur,
        offset_x: 0.0,
        offset_y,
    }
}

const LIGHT_ACCENT: Color = Color::rgb(0x00, 0x7A, 0xFF);
const DARK_ACCENT: Color = Color::rgb(0x0A, 0x84, 0xFF);
/// The focus glow's opacity: half on light, more on dark to stay bright.
const LIGHT_GLOW_ALPHA: u8 = 0x80;
const DARK_GLOW_ALPHA: u8 = 0xB0;
const LIGHT_GLOW: Color = Color::rgba(0x00, 0x7A, 0xFF, LIGHT_GLOW_ALPHA);
const DARK_GLOW: Color = Color::rgba(0x0A, 0x84, 0xFF, DARK_GLOW_ALPHA);

/// The Cupertino light theme.
pub static CUPERTINO_LIGHT: CupertinoTheme = Themed {
    skin: Skin {
        bg: Color::rgb(0xEC, 0xEC, 0xEC),
        surface: Color::rgb(0xFF, 0xFF, 0xFF),
        border: Color::rgb(0xCF, 0xCF, 0xCF),
        text: Color::rgb(0x26, 0x26, 0x26),
        text_secondary: Color::rgb(0x80, 0x80, 0x80),
        accent: LIGHT_ACCENT,
        button: Color::rgb(0xFF, 0xFF, 0xFF),
        button_hovered: Color::rgb(0xF2, 0xF2, 0xF2),
        button_pressed: Color::rgb(0xDE, 0xDE, 0xDE),
        input_bg: Color::rgb(0xFF, 0xFF, 0xFF),
        input_focused_bg: Color::rgb(0xFF, 0xFF, 0xFF),
        input_focused_border: LIGHT_ACCENT,
        track: Color::rgb(0xD6, 0xD6, 0xD6),
        selected_bg: Color::rgb(0x00, 0x64, 0xE1),
        selected_fg: Color::rgb(0xFF, 0xFF, 0xFF),
        divider: Color::rgb(0xD9, 0xD9, 0xD9),
        link: Color::rgb(0x00, 0x68, 0xDA),
        dirty: Color::rgb(0xFF, 0x95, 0x00),
        attention: LIGHT_ACCENT,
        error: Color::rgb(0xFF, 0x3B, 0x30),
        success: Color::rgb(0x28, 0xCD, 0x41),
        shape: SHAPE,
        metrics: METRICS,
        state: STATE,
        focus: focus(LIGHT_GLOW),
        popup_shadow: Some(shadow(0x38, 14.0, 5.0)),
        dialog_shadow: Some(shadow(0x48, 28.0, 10.0)),
        backdrop: Backdrop::Vibrancy,
    },
    look: CupertinoLook {
        control_shadow: shadow(0x2A, 2.0, 1.0),
        knob_shadow: shadow(0x40, 3.0, 1.0),
        knob: Color::rgb(0xFF, 0xFF, 0xFF),
        knob_pressed: Color::rgb(0xF0, 0xF0, 0xF0),
        switch_off: Color::rgb(0xE0, 0xE0, 0xE1),
        segment: Color::rgb(0xDD, 0xDD, 0xDD),
        segment_selected: Color::rgb(0xFF, 0xFF, 0xFF),
        scroll_thumb: Color::rgba(0, 0, 0, 0x60),
        glow: LIGHT_GLOW_ALPHA,
    },
};

/// The Cupertino dark theme.
pub static CUPERTINO_DARK: CupertinoTheme = Themed {
    skin: Skin {
        bg: Color::rgb(0x1E, 0x1E, 0x1E),
        surface: Color::rgb(0x2A, 0x2A, 0x2A),
        border: Color::rgb(0x48, 0x48, 0x48),
        text: Color::rgb(0xE5, 0xE5, 0xE5),
        text_secondary: Color::rgb(0x9A, 0x9A, 0x9A),
        accent: DARK_ACCENT,
        button: Color::rgb(0x4A, 0x4A, 0x4A),
        button_hovered: Color::rgb(0x54, 0x54, 0x54),
        button_pressed: Color::rgb(0x66, 0x66, 0x66),
        input_bg: Color::rgb(0x2A, 0x2A, 0x2A),
        input_focused_bg: Color::rgb(0x2A, 0x2A, 0x2A),
        input_focused_border: DARK_ACCENT,
        track: Color::rgb(0x40, 0x40, 0x40),
        selected_bg: Color::rgb(0x00, 0x58, 0xD0),
        selected_fg: Color::rgb(0xFF, 0xFF, 0xFF),
        divider: Color::rgb(0x38, 0x38, 0x38),
        link: Color::rgb(0x41, 0x9C, 0xFF),
        dirty: Color::rgb(0xFF, 0x9F, 0x0A),
        attention: DARK_ACCENT,
        error: Color::rgb(0xFF, 0x45, 0x3A),
        success: Color::rgb(0x32, 0xD7, 0x4B),
        shape: SHAPE,
        metrics: METRICS,
        state: STATE,
        focus: focus(DARK_GLOW),
        popup_shadow: Some(shadow(0x70, 14.0, 5.0)),
        dialog_shadow: Some(shadow(0x80, 28.0, 10.0)),
        backdrop: Backdrop::Vibrancy,
    },
    look: CupertinoLook {
        control_shadow: shadow(0x60, 2.0, 1.0),
        knob_shadow: shadow(0x70, 3.0, 1.0),
        knob: Color::rgb(0xEE, 0xEE, 0xEE),
        knob_pressed: Color::rgb(0xD8, 0xD8, 0xD8),
        switch_off: Color::rgb(0x4A, 0x4A, 0x4A),
        segment: Color::rgb(0x2E, 0x2E, 0x2E),
        segment_selected: Color::rgb(0x5C, 0x5C, 0x5C),
        scroll_thumb: Color::rgba(0xFF, 0xFF, 0xFF, 0x60),
        glow: DARK_GLOW_ALPHA,
    },
};
