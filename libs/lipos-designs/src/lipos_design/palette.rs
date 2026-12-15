// SPDX-License-Identifier: MIT OR Apache-2.0
//! The Lipos light and dark skins.

use lipos::render::{BoxShadow, Color};
use lipos::theme::{Backdrop, FocusRing, Metrics, Shape, StateLayer};

use super::LiposLook;
use crate::skin::{Skin, Themed};

const ACCENT: Color = Color::rgb(0x5E, 0x6A, 0xD2);

const SHAPE: Shape = Shape::DEFAULT
    .with_control_radius(6.0)
    .with_panel_radius(8.0)
    .with_border_width(1.0);

const METRICS: Metrics = Metrics::DEFAULT
    .with_control_pad(10.0, 4.0)
    .with_control_min_height(28.0)
    .with_row_height(28.0)
    .with_indicator(14.0, 1.75)
    .with_label_gap(8.0)
    .with_slider(3.0, 7.0)
    .with_scrollbar(6.0, 24.0)
    .with_rows(28.0, 28.0, 4.0)
    .with_field(28.0, 5.0);

const FOCUS: FocusRing = FocusRing::new(Color::rgba(0x5E, 0x6A, 0xD2, 178))
    .with_width(2.0)
    .with_offset(1.0)
    .with_follows_shape(true);

/// Lipos light: near-white paper, hairline grey borders.
pub static LIPOS_LIGHT: Themed<LiposLook> = Themed {
    skin: Skin {
        bg: Color::rgb(0xFB, 0xFB, 0xFC),
        surface: Color::rgb(0xFF, 0xFF, 0xFF),
        border: Color::rgb(0xE4, 0xE4, 0xE8),
        text: Color::rgb(0x16, 0x17, 0x1A),
        text_secondary: Color::rgb(0x6B, 0x6F, 0x76),
        accent: ACCENT,
        button: Color::rgb(0xFF, 0xFF, 0xFF),
        button_hovered: Color::rgb(0xF4, 0xF4, 0xF6),
        button_pressed: Color::rgb(0xEC, 0xEC, 0xEF),
        input_bg: Color::rgb(0xFF, 0xFF, 0xFF),
        input_focused_bg: Color::rgb(0xFF, 0xFF, 0xFF),
        input_focused_border: ACCENT,
        track: Color::rgb(0xE4, 0xE4, 0xE8),
        selected_bg: Color::rgb(0xE7, 0xE9, 0xF8),
        selected_fg: Color::rgb(0x16, 0x17, 0x1A),
        divider: Color::rgb(0xEC, 0xEC, 0xEF),
        link: Color::rgb(0x4B, 0x56, 0xC4),
        dirty: Color::rgb(0xD9, 0x8E, 0x04),
        attention: ACCENT,
        error: Color::rgb(0xD9, 0x3F, 0x3F),
        success: Color::rgb(0x2E, 0x9E, 0x5B),
        shape: SHAPE,
        metrics: METRICS,
        state: StateLayer::DEFAULT.with_hover(10).with_pressed(20),
        focus: FOCUS,
        popup_shadow: Some(BoxShadow {
            color: Color::rgba(0, 0, 0, 40),
            blur: 16.0,
            offset_x: 0.0,
            offset_y: 6.0,
        }),
        dialog_shadow: Some(BoxShadow {
            color: Color::rgba(0, 0, 0, 56),
            blur: 32.0,
            offset_x: 0.0,
            offset_y: 12.0,
        }),
        backdrop: Backdrop::None,
    },
    look: LiposLook {
        on_accent: Color::WHITE,
        raised: Color::rgb(0xFF, 0xFF, 0xFF),
        raised_hovered: Color::rgb(0xF4, 0xF4, 0xF6),
        border_hovered: Color::rgb(0xD4, 0xD4, 0xDA),
        mark_border: Color::rgb(0x8B, 0x8F, 0x97),
        highlight: Color::TRANSPARENT,
        row_hovered: Color::rgb(0xF0, 0xF0, 0xF3),
        knob: Color::rgb(0x16, 0x17, 0x1A),
        thumb: Color::rgba(0x16, 0x17, 0x1A, 60),
    },
};

/// Lipos dark, the primary palette: graphite layers, quiet borders.
pub static LIPOS_DARK: Themed<LiposLook> = Themed {
    skin: Skin {
        bg: Color::rgb(0x0F, 0x10, 0x11),
        surface: Color::rgb(0x17, 0x18, 0x1A),
        border: Color::rgb(0x26, 0x27, 0x2B),
        text: Color::rgb(0xEE, 0xEF, 0xF1),
        text_secondary: Color::rgb(0x8A, 0x8F, 0x98),
        accent: ACCENT,
        button: Color::rgb(0x1F, 0x20, 0x23),
        button_hovered: Color::rgb(0x25, 0x26, 0x2A),
        button_pressed: Color::rgb(0x17, 0x18, 0x1A),
        input_bg: Color::rgb(0x17, 0x18, 0x1A),
        input_focused_bg: Color::rgb(0x17, 0x18, 0x1A),
        input_focused_border: ACCENT,
        track: Color::rgb(0x2C, 0x2D, 0x32),
        // #5E6AD2 at 20% over the surface.
        selected_bg: Color::rgb(0x25, 0x27, 0x3B),
        selected_fg: Color::rgb(0xEE, 0xEF, 0xF1),
        divider: Color::rgb(0x22, 0x23, 0x26),
        link: Color::rgb(0x8B, 0x94, 0xF0),
        dirty: Color::rgb(0xF2, 0xB1, 0x3A),
        attention: Color::rgb(0x7C, 0x86, 0xE6),
        error: Color::rgb(0xEB, 0x5F, 0x5F),
        success: Color::rgb(0x4C, 0xB7, 0x82),
        shape: SHAPE,
        metrics: METRICS,
        state: StateLayer::DEFAULT.with_hover(13).with_pressed(24),
        focus: FOCUS,
        popup_shadow: Some(BoxShadow {
            color: Color::rgba(0, 0, 0, 140),
            blur: 24.0,
            offset_x: 0.0,
            offset_y: 8.0,
        }),
        dialog_shadow: Some(BoxShadow {
            color: Color::rgba(0, 0, 0, 170),
            blur: 32.0,
            offset_x: 0.0,
            offset_y: 16.0,
        }),
        backdrop: Backdrop::None,
    },
    look: LiposLook {
        on_accent: Color::WHITE,
        raised: Color::rgb(0x1F, 0x20, 0x23),
        raised_hovered: Color::rgb(0x25, 0x26, 0x2A),
        border_hovered: Color::rgb(0x33, 0x34, 0x3A),
        mark_border: Color::rgb(0x70, 0x74, 0x7C),
        highlight: Color::rgba(0xFF, 0xFF, 0xFF, 15),
        row_hovered: Color::rgba(0xFF, 0xFF, 0xFF, 13),
        knob: Color::WHITE,
        thumb: Color::rgba(0xFF, 0xFF, 0xFF, 50),
    },
};
