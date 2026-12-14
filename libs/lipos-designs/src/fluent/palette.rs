// SPDX-License-Identifier: MIT OR Apache-2.0
//! The Fluent light and dark skins.

use lipos::render::{BoxShadow, Color};
use lipos::theme::{Backdrop, FocusRing, Metrics, Shape, StateLayer};

use super::FluentLook;
use crate::skin::{Skin, Themed};

const SHAPE: Shape = Shape::DEFAULT
    .with_control_radius(4.0)
    .with_panel_radius(8.0)
    .with_border_width(1.0);

const METRICS: Metrics = Metrics::DEFAULT
    .with_control_pad(12.0, 6.0)
    .with_control_min_height(32.0)
    .with_row_height(32.0)
    .with_indicator(20.0, 1.5)
    .with_label_gap(8.0)
    .with_slider(4.0, 10.0)
    .with_scrollbar(6.0, 24.0)
    .with_rows(32.0, 32.0, 4.0)
    .with_field(32.0, 6.0)
    .with_field_pad_x(11.0);

const STATE: StateLayer = StateLayer::DEFAULT.with_hover(10).with_pressed(20);

/// The double ring's outer colour; the look adds the inner bg line.
const fn focus(color: Color) -> FocusRing {
    FocusRing::new(color)
        .with_width(2.0)
        .with_offset(3.0)
        .with_follows_shape(true)
}

/// The Fluent light theme.
pub static FLUENT_LIGHT: Themed<FluentLook> = Themed {
    skin: Skin {
        bg: Color::rgb(0xF3, 0xF3, 0xF3),
        surface: Color::rgb(0xFF, 0xFF, 0xFF),
        border: Color::rgb(0xE5, 0xE5, 0xE5),
        text: Color::rgb(0x1A, 0x1A, 0x1A),
        text_secondary: Color::rgb(0x5D, 0x5D, 0x5D),
        accent: Color::rgb(0x00, 0x5F, 0xB8),
        button: Color::rgb(0xFF, 0xFF, 0xFF),
        button_hovered: Color::rgb(0xF9, 0xF9, 0xF9),
        button_pressed: Color::rgb(0xF5, 0xF5, 0xF5),
        input_bg: Color::rgb(0xFF, 0xFF, 0xFF),
        input_focused_bg: Color::rgb(0xFF, 0xFF, 0xFF),
        input_focused_border: Color::rgb(0x00, 0x5F, 0xB8),
        track: Color::rgb(0x8A, 0x8A, 0x8A),
        selected_bg: Color::rgb(0xEA, 0xEA, 0xEA),
        selected_fg: Color::rgb(0x1A, 0x1A, 0x1A),
        divider: Color::rgb(0xE5, 0xE5, 0xE5),
        link: Color::rgb(0x00, 0x5F, 0xB8),
        dirty: Color::rgb(0x9D, 0x5D, 0x00),
        attention: Color::rgb(0x00, 0x5F, 0xB8),
        error: Color::rgb(0xC4, 0x2B, 0x1C),
        success: Color::rgb(0x0F, 0x7B, 0x0F),
        shape: SHAPE,
        metrics: METRICS,
        state: STATE,
        focus: focus(Color::rgb(0x1A, 0x1A, 0x1A)),
        popup_shadow: Some(BoxShadow {
            color: Color::rgba(0, 0, 0, 0x30),
            blur: 16.0,
            offset_x: 0.0,
            offset_y: 6.0,
        }),
        dialog_shadow: Some(BoxShadow {
            color: Color::rgba(0, 0, 0, 0x40),
            blur: 32.0,
            offset_x: 0.0,
            offset_y: 12.0,
        }),
        backdrop: Backdrop::Mica,
    },
    look: FluentLook {
        edge_bottom: Color::rgb(0xCC, 0xCC, 0xCC),
        subtle: Color::rgb(0xF0, 0xF0, 0xF0),
        subtle_selected: Color::rgb(0xEA, 0xEA, 0xEA),
    },
};

/// The Fluent dark theme.
pub static FLUENT_DARK: Themed<FluentLook> = Themed {
    skin: Skin {
        bg: Color::rgb(0x20, 0x20, 0x20),
        surface: Color::rgb(0x2B, 0x2B, 0x2B),
        border: Color::rgb(0x3A, 0x3A, 0x3A),
        text: Color::rgb(0xFF, 0xFF, 0xFF),
        text_secondary: Color::rgb(0xC5, 0xC5, 0xC5),
        accent: Color::rgb(0x60, 0xCD, 0xFF),
        button: Color::rgb(0x2D, 0x2D, 0x2D),
        button_hovered: Color::rgb(0x32, 0x32, 0x32),
        button_pressed: Color::rgb(0x27, 0x27, 0x27),
        input_bg: Color::rgb(0x2D, 0x2D, 0x2D),
        input_focused_bg: Color::rgb(0x1F, 0x1F, 0x1F),
        input_focused_border: Color::rgb(0x60, 0xCD, 0xFF),
        track: Color::rgb(0x9A, 0x9A, 0x9A),
        selected_bg: Color::rgb(0x38, 0x38, 0x38),
        selected_fg: Color::rgb(0xFF, 0xFF, 0xFF),
        divider: Color::rgb(0x3A, 0x3A, 0x3A),
        link: Color::rgb(0x99, 0xEB, 0xFF),
        dirty: Color::rgb(0xFC, 0xE1, 0x00),
        attention: Color::rgb(0x60, 0xCD, 0xFF),
        error: Color::rgb(0xFF, 0x99, 0xA4),
        success: Color::rgb(0x6C, 0xCB, 0x5F),
        shape: SHAPE,
        metrics: METRICS,
        state: STATE,
        focus: focus(Color::rgb(0xFF, 0xFF, 0xFF)),
        popup_shadow: Some(BoxShadow {
            color: Color::rgba(0, 0, 0, 0x60),
            blur: 16.0,
            offset_x: 0.0,
            offset_y: 6.0,
        }),
        dialog_shadow: Some(BoxShadow {
            color: Color::rgba(0, 0, 0, 0x80),
            blur: 32.0,
            offset_x: 0.0,
            offset_y: 12.0,
        }),
        backdrop: Backdrop::Mica,
    },
    look: FluentLook {
        edge_bottom: Color::rgb(0x30, 0x30, 0x30),
        subtle: Color::rgb(0x33, 0x33, 0x33),
        subtle_selected: Color::rgb(0x38, 0x38, 0x38),
    },
};
