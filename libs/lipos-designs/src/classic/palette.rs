// SPDX-License-Identifier: MIT OR Apache-2.0
//! The classic skins: the grey 3D desktop palette and a dark variant of it.

use lipos::render::Color;
use lipos::theme::{Backdrop, FocusRing, Metrics, Shape, StateLayer};

use super::ClassicLook;
use crate::skin::Skin;

/// Square corners, 1 px outlines.
const SHAPE: Shape = Shape::DEFAULT
    .with_control_radius(0.0)
    .with_panel_radius(0.0)
    .with_border_width(1.0);

/// Compact desktop sizes: 23 px buttons, 13 px indicators, 16 px scroll bars.
const METRICS: Metrics = Metrics::DEFAULT
    .with_control_pad(8.0, 3.0)
    .with_control_min_height(23.0)
    .with_row_height(22.0)
    .with_indicator(13.0, 2.0)
    .with_label_gap(5.0)
    .with_slider(4.0, 5.0)
    .with_scrollbar(16.0, 16.0)
    .with_rows(20.0, 20.0, 2.0)
    .with_field(23.0, 2.0);

/// No hover tint; pressing is shown by the sunken bevel.
const STATE: StateLayer = StateLayer::DEFAULT.with_hover(0).with_pressed(48);

/// A dotted 1 px ring 3 px inside the focused control.
const fn focus(color: Color) -> FocusRing {
    FocusRing::new(color)
        .with_width(1.0)
        .with_offset(-3.0)
        .with_follows_shape(false)
}

/// The grey desktop: #C0C0C0 face, white wells, navy selection.
pub(super) const LIGHT_SKIN: Skin = Skin {
    bg: Color::rgb(0xC0, 0xC0, 0xC0),
    surface: Color::rgb(0xC0, 0xC0, 0xC0),
    border: Color::rgb(0x80, 0x80, 0x80),
    text: Color::rgb(0x00, 0x00, 0x00),
    text_secondary: Color::rgb(0x40, 0x40, 0x40),
    accent: Color::rgb(0x00, 0x00, 0x80),
    button: Color::rgb(0xC0, 0xC0, 0xC0),
    button_hovered: Color::rgb(0xCE, 0xCE, 0xCE),
    button_pressed: Color::rgb(0xC0, 0xC0, 0xC0),
    input_bg: Color::rgb(0xFF, 0xFF, 0xFF),
    input_focused_bg: Color::rgb(0xFF, 0xFF, 0xFF),
    input_focused_border: Color::rgb(0x00, 0x00, 0x00),
    track: Color::rgb(0xC0, 0xC0, 0xC0),
    selected_bg: Color::rgb(0x00, 0x00, 0x80),
    selected_fg: Color::rgb(0xFF, 0xFF, 0xFF),
    divider: Color::rgb(0x80, 0x80, 0x80),
    link: Color::rgb(0x00, 0x00, 0xEE),
    dirty: Color::rgb(0x00, 0x00, 0x80),
    attention: Color::rgb(0x80, 0x60, 0x00),
    error: Color::rgb(0xB0, 0x00, 0x00),
    success: Color::rgb(0x00, 0x70, 0x00),
    shape: SHAPE,
    metrics: METRICS,
    state: STATE,
    focus: focus(Color::rgb(0x00, 0x00, 0x00)),
    popup_shadow: None,
    dialog_shadow: None,
    backdrop: Backdrop::None,
};

/// The light bevel colours.
pub(super) const LIGHT_LOOK: ClassicLook = ClassicLook {
    highlight: Color::rgb(0xFF, 0xFF, 0xFF),
    light: Color::rgb(0xDF, 0xDF, 0xDF),
    shadow: Color::rgb(0x80, 0x80, 0x80),
    dark_shadow: Color::rgb(0x00, 0x00, 0x00),
    trough: Color::rgb(0xE0, 0xE0, 0xE0),
};

/// The same desktop at night: #3C3C3C face, near-black wells, blue selection.
pub(super) const DARK_SKIN: Skin = Skin {
    bg: Color::rgb(0x3C, 0x3C, 0x3C),
    surface: Color::rgb(0x3C, 0x3C, 0x3C),
    border: Color::rgb(0x26, 0x26, 0x26),
    text: Color::rgb(0xE8, 0xE8, 0xE8),
    text_secondary: Color::rgb(0xB0, 0xB0, 0xB0),
    accent: Color::rgb(0x2A, 0x5F, 0xA8),
    button: Color::rgb(0x3C, 0x3C, 0x3C),
    button_hovered: Color::rgb(0x48, 0x48, 0x48),
    button_pressed: Color::rgb(0x3C, 0x3C, 0x3C),
    input_bg: Color::rgb(0x1E, 0x1E, 0x1E),
    input_focused_bg: Color::rgb(0x1E, 0x1E, 0x1E),
    input_focused_border: Color::rgb(0xE8, 0xE8, 0xE8),
    track: Color::rgb(0x3C, 0x3C, 0x3C),
    selected_bg: Color::rgb(0x2A, 0x5F, 0xA8),
    selected_fg: Color::rgb(0xFF, 0xFF, 0xFF),
    divider: Color::rgb(0x26, 0x26, 0x26),
    link: Color::rgb(0x8A, 0xB4, 0xF8),
    dirty: Color::rgb(0x2A, 0x5F, 0xA8),
    attention: Color::rgb(0xC0, 0x90, 0x20),
    error: Color::rgb(0xE0, 0x50, 0x50),
    success: Color::rgb(0x40, 0xB0, 0x40),
    shape: SHAPE,
    metrics: METRICS,
    state: STATE,
    focus: focus(Color::rgb(0xE8, 0xE8, 0xE8)),
    popup_shadow: None,
    dialog_shadow: None,
    backdrop: Backdrop::None,
};

/// The dark bevel colours.
pub(super) const DARK_LOOK: ClassicLook = ClassicLook {
    highlight: Color::rgb(0x6E, 0x6E, 0x6E),
    light: Color::rgb(0x55, 0x55, 0x55),
    shadow: Color::rgb(0x26, 0x26, 0x26),
    dark_shadow: Color::rgb(0x10, 0x10, 0x10),
    trough: Color::rgb(0x2C, 0x2C, 0x2C),
};
