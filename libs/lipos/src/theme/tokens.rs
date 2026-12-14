// SPDX-License-Identifier: MIT OR Apache-2.0
//! Design tokens beyond colour: shape, state layers, focus ring and
//! elevation. Lengths are logical pixels.
//!
//! The structs are `#[non_exhaustive]` so tokens can be added without breaking
//! themes; a theme outside this crate starts from `DEFAULT` (or
//! [`FocusRing::new`]) and changes fields with the `with_*` builders.

use crate::canvas::{Color, Radii};

/// Corner radii and outline width of controls and panels.
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub struct Shape {
    /// Corner radius of buttons, fields, checkboxes, list rows.
    pub control_radius: f32,
    /// Corner radius of cards, popups, dialogs, toasts.
    pub panel_radius: f32,
    /// Width of control and panel outlines.
    pub border_width: f32,
}

impl Shape {
    /// The look Lipos has always had: 4 px controls, 6 px panels, 1 px outlines.
    pub const DEFAULT: Self = Self {
        control_radius: lipos_raster::CONTROL_RADIUS as f32,
        panel_radius: lipos_raster::PANEL_RADIUS as f32,
        border_width: 1.0,
    };

    /// With another control corner radius.
    pub const fn with_control_radius(mut self, radius: f32) -> Self {
        self.control_radius = radius;
        self
    }

    /// With another panel corner radius.
    pub const fn with_panel_radius(mut self, radius: f32) -> Self {
        self.panel_radius = radius;
        self
    }

    /// With another outline width.
    pub const fn with_border_width(mut self, width: f32) -> Self {
        self.border_width = width;
        self
    }

    /// Radii of a control.
    pub const fn control(&self) -> Radii {
        Radii::all(self.control_radius)
    }

    /// Radii of a panel.
    pub const fn panel(&self) -> Radii {
        Radii::all(self.panel_radius)
    }
}

/// Sizes of controls: what a touch, desktop or dense design changes. Widgets
/// read them in layout and paint; a size an app sets on a widget wins.
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub struct Metrics {
    /// Horizontal padding inside a button.
    pub control_pad_x: f32,
    /// Vertical padding inside a button.
    pub control_pad_y: f32,
    /// Smallest height of a button (0: as tall as its text and padding).
    pub control_min_height: f32,
    /// Smallest height of a checkbox, radio row, switch, and the thickness of
    /// a slider.
    pub row_height: f32,
    /// Side of a checkbox box and diameter of a radio dot.
    pub indicator_size: f32,
    /// Stroke width of the check mark.
    pub indicator_stroke: f32,
    /// Gap between an indicator and its label.
    pub label_gap: f32,
    /// Thickness of a slider track.
    pub track_thickness: f32,
    /// Half the size of a slider thumb.
    pub thumb_radius: f32,
    /// Width of a scroll bar.
    pub scrollbar_width: f32,
    /// Shortest scroll bar thumb.
    pub scroll_thumb_min: f32,
    /// Row height of a list view that sets none.
    pub list_row_height: f32,
    /// Smallest row height of a drop-down list.
    pub menu_row_height: f32,
    /// Padding inside a menu popup.
    pub popup_pad: f32,
    /// Smallest height of a drop-down's field.
    pub field_height: f32,
    /// Space above and below the text of a drop-down's field and of its rows.
    pub field_pad_y: f32,
    /// Space left and right of the text in a text field (a drop-down's field
    /// keeps at least 8).
    pub field_pad_x: f32,
}

impl Metrics {
    /// The sizes Lipos has always had: compact desktop controls.
    pub const DEFAULT: Self = Self {
        control_pad_x: 6.0,
        control_pad_y: 6.0,
        control_min_height: 0.0,
        row_height: 24.0,
        indicator_size: 16.0,
        indicator_stroke: 2.0,
        label_gap: 6.0,
        track_thickness: 4.0,
        thumb_radius: 8.0,
        scrollbar_width: 6.0,
        scroll_thumb_min: 24.0,
        list_row_height: 28.0,
        menu_row_height: 32.0,
        popup_pad: 4.0,
        field_height: 36.0,
        field_pad_y: 8.0,
        field_pad_x: 4.0,
    };

    /// With other button padding.
    pub const fn with_control_pad(mut self, x: f32, y: f32) -> Self {
        self.control_pad_x = x;
        self.control_pad_y = y;
        self
    }

    /// With another smallest button height.
    pub const fn with_control_min_height(mut self, h: f32) -> Self {
        self.control_min_height = h;
        self
    }

    /// With another row height for checkboxes, radios, switches and sliders.
    pub const fn with_row_height(mut self, h: f32) -> Self {
        self.row_height = h;
        self
    }

    /// With another indicator size and check stroke.
    pub const fn with_indicator(mut self, size: f32, stroke: f32) -> Self {
        self.indicator_size = size;
        self.indicator_stroke = stroke;
        self
    }

    /// With another gap between indicators and labels.
    pub const fn with_label_gap(mut self, gap: f32) -> Self {
        self.label_gap = gap;
        self
    }

    /// With another slider track thickness and thumb half-size.
    pub const fn with_slider(mut self, track: f32, thumb_radius: f32) -> Self {
        self.track_thickness = track;
        self.thumb_radius = thumb_radius;
        self
    }

    /// With another scroll bar width and shortest thumb.
    pub const fn with_scrollbar(mut self, width: f32, thumb_min: f32) -> Self {
        self.scrollbar_width = width;
        self.scroll_thumb_min = thumb_min;
        self
    }

    /// With other list, drop-down and menu row sizes.
    pub const fn with_rows(mut self, list: f32, menu: f32, popup_pad: f32) -> Self {
        self.list_row_height = list;
        self.menu_row_height = menu;
        self.popup_pad = popup_pad;
        self
    }

    /// With another drop-down field height and text padding.
    pub const fn with_field(mut self, height: f32, pad_y: f32) -> Self {
        self.field_height = height;
        self.field_pad_y = pad_y;
        self
    }

    /// With another space left and right of a text field's text.
    pub const fn with_field_pad_x(mut self, pad: f32) -> Self {
        self.field_pad_x = pad;
        self
    }
}

/// How strongly a filled control is tinted towards the text colour under the
/// pointer and while pressed (alpha of the tint, 0–255).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct StateLayer {
    /// Tint alpha under the pointer.
    pub hover: u8,
    /// Tint alpha while pressed.
    pub pressed: u8,
}

impl StateLayer {
    /// About 14 % hovered, 28 % pressed.
    pub const DEFAULT: Self = Self {
        hover: 36,
        pressed: 72,
    };

    /// With another hover alpha.
    pub const fn with_hover(mut self, alpha: u8) -> Self {
        self.hover = alpha;
        self
    }

    /// With another pressed alpha.
    pub const fn with_pressed(mut self, alpha: u8) -> Self {
        self.pressed = alpha;
        self
    }
}

/// The outline drawn around the widget with the keyboard focus.
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub struct FocusRing {
    /// Ring colour.
    pub color: Color,
    /// Ring width.
    pub width: f32,
    /// Gap between the widget's bounds and the ring (negative: inside).
    pub offset: f32,
    /// Round the ring with the control radius instead of square corners.
    pub follows_shape: bool,
}

impl FocusRing {
    /// A square 2 px ring of `color` on the widget's bounds.
    pub const fn new(color: Color) -> Self {
        Self {
            color,
            width: 2.0,
            offset: 0.0,
            follows_shape: false,
        }
    }

    /// With another width.
    pub const fn with_width(mut self, width: f32) -> Self {
        self.width = width;
        self
    }

    /// With another gap to the widget.
    pub const fn with_offset(mut self, offset: f32) -> Self {
        self.offset = offset;
        self
    }

    /// Rounded like a control (`true`) or square (`false`).
    pub const fn with_follows_shape(mut self, follows: bool) -> Self {
        self.follows_shape = follows;
        self
    }
}

/// Surfaces that float above the window, for [`Theme::elevation`](super::Theme::elevation).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Elevation {
    /// Drop-down lists, menus and toasts.
    Popup,
    /// Modal dialogs.
    Dialog,
}

/// The shadow a theme casts under `level`, or none.
pub(crate) fn draw_elevation(
    cx: &mut crate::render_ctx::RenderCtx<'_>,
    level: Elevation,
    rect: crate::layout::Rect,
    radii: Radii,
) {
    if let Some(shadow) = cx.theme.elevation(level) {
        cx.canvas.draw_shadow(rect, radii, &shadow);
    }
}
