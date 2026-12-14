// SPDX-License-Identifier: MIT OR Apache-2.0
//! The Material 3 baseline scheme, light and dark, and the shared tokens.

use lipos::render::{BoxShadow, Color};
use lipos::theme::{Backdrop, FocusRing, Metrics, Shape, StateLayer};

use super::MaterialLook;
use crate::skin::{Skin, Themed};

/// `0xRRGGBB` as an opaque colour.
const fn hex(v: u32) -> Color {
    Color::rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

/// Menus and text fields have 4 px corners (buttons are pills, drawn by the look).
const SHAPE: Shape = Shape::DEFAULT
    .with_control_radius(4.0)
    .with_panel_radius(4.0)
    .with_border_width(1.0);

/// 40 px controls and rows, 18 px marks, 48 px menu items. Buttons pad 16 px
/// (the small button's), which leaves a spin box's field room for its value.
const METRICS: Metrics = Metrics::DEFAULT
    .with_control_pad(16.0, 10.0)
    .with_control_min_height(40.0)
    .with_row_height(40.0)
    .with_indicator(18.0, 2.0)
    .with_label_gap(12.0)
    .with_slider(4.0, 10.0)
    .with_scrollbar(6.0, 32.0)
    .with_rows(40.0, 48.0, 8.0)
    .with_field(40.0, 8.0)
    .with_field_pad_x(16.0);

/// State layers: 8 % hovered, 12 % pressed.
const STATE: StateLayer = StateLayer::DEFAULT.with_hover(20).with_pressed(31);

/// A 3 px ring 2 px out, as round as the control.
const fn focus(color: Color) -> FocusRing {
    FocusRing::new(color)
        .with_width(3.0)
        .with_offset(2.0)
        .with_follows_shape(true)
}

/// Elevation level 2 (menus) and 3 (dialogs).
const POPUP_SHADOW: BoxShadow = BoxShadow {
    color: Color::rgba(0, 0, 0, 70),
    blur: 8.0,
    offset_x: 0.0,
    offset_y: 3.0,
};
const DIALOG_SHADOW: BoxShadow = BoxShadow {
    color: Color::rgba(0, 0, 0, 80),
    blur: 14.0,
    offset_x: 0.0,
    offset_y: 5.0,
};

/// Material on the light baseline scheme.
pub static MATERIAL_LIGHT: Themed<MaterialLook> = Themed {
    skin: Skin {
        bg: hex(0xFEF7FF),
        surface: hex(0xF3EDF7),
        border: hex(0x79747E),
        text: hex(0x1D1B20),
        text_secondary: hex(0x49454F),
        accent: hex(0x6750A4),
        button: hex(0xE8DEF8),
        // Secondary container under 8 % / 12 % on-secondary-container.
        button_hovered: hex(0xD8CEE8),
        button_pressed: hex(0xD0C6DF),
        input_bg: hex(0xE6E0E9),
        input_focused_bg: hex(0xE6E0E9),
        input_focused_border: hex(0x6750A4),
        track: hex(0xE8DEF8),
        selected_bg: hex(0xE8DEF8),
        selected_fg: hex(0x1D192B),
        divider: hex(0xCAC4D0),
        link: hex(0x6750A4),
        dirty: hex(0x6750A4),
        attention: hex(0x7D5260),
        error: hex(0xB3261E),
        success: hex(0x386A20),
        shape: SHAPE,
        metrics: METRICS,
        state: STATE,
        focus: focus(hex(0x625B71)),
        popup_shadow: Some(POPUP_SHADOW),
        dialog_shadow: Some(DIALOG_SHADOW),
        backdrop: Backdrop::None,
    },
    look: MaterialLook {
        primary: hex(0x6750A4),
        on_primary: hex(0xFFFFFF),
        on_secondary_container: hex(0x1D192B),
        surface_container_highest: hex(0xE6E0E9),
        outline: hex(0x79747E),
    },
};

/// Material on the dark baseline scheme.
pub static MATERIAL_DARK: Themed<MaterialLook> = Themed {
    skin: Skin {
        bg: hex(0x141218),
        surface: hex(0x211F26),
        border: hex(0x938F99),
        text: hex(0xE6E0E9),
        text_secondary: hex(0xCAC4D0),
        accent: hex(0xD0BCFF),
        button: hex(0x4A4458),
        // Secondary container under 8 % / 12 % on-secondary-container.
        button_hovered: hex(0x575065),
        button_pressed: hex(0x5D566B),
        input_bg: hex(0x36343B),
        input_focused_bg: hex(0x36343B),
        input_focused_border: hex(0xD0BCFF),
        track: hex(0x4A4458),
        selected_bg: hex(0x4A4458),
        selected_fg: hex(0xE8DEF8),
        divider: hex(0x49454F),
        link: hex(0xD0BCFF),
        dirty: hex(0xD0BCFF),
        attention: hex(0xEFB8C8),
        error: hex(0xF2B8B5),
        success: hex(0x9CD67D),
        shape: SHAPE,
        metrics: METRICS,
        state: STATE,
        focus: focus(hex(0xCCC2DC)),
        popup_shadow: Some(POPUP_SHADOW),
        dialog_shadow: Some(DIALOG_SHADOW),
        backdrop: Backdrop::None,
    },
    look: MaterialLook {
        primary: hex(0xD0BCFF),
        on_primary: hex(0x381E72),
        on_secondary_container: hex(0xE8DEF8),
        surface_container_highest: hex(0x36343B),
        outline: hex(0x938F99),
    },
};
