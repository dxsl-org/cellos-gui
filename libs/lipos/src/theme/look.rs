// SPDX-License-Identifier: MIT OR Apache-2.0
//! [`Look`]: how a theme paints the chrome of the standard controls, the part
//! a design system changes beyond colours and sizes. Widgets keep their state
//! and events and draw their content (labels, typed text, children); the look
//! draws the rest and says what colour the content takes.
//!
//! Every method has a default, the basic look ([`basic`]), so a design
//! overrides only what it draws differently and may call a `basic` function
//! for the rest. Rectangles are logical pixels in the widget's coordinates.

use crate::canvas::Color;
use crate::layout::{Point, Rect, Size};
use crate::node::RenderCtx;

use super::Theme;

pub mod basic;

/// How far outside the focused widget's bounds a focus ring may paint.
pub const FOCUS_RING_REACH: f32 = 8.0;

/// What kind of control a widget is, for a look that shapes something around
/// it (the focus ring) differently per kind.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum ControlKind {
    /// Anything else (rows of marks, sliders, custom widgets).
    #[default]
    Other,
    /// A push button.
    Button,
    /// A text field or a drop-down's field.
    Field,
}

/// How a theme paints the standard controls. See the module docs.
pub trait Look {
    /// A push button's background and edge (`b` is the whole button);
    /// returns the label colour.
    fn button(&self, cx: &mut RenderCtx<'_>, b: Rect, hovered: bool, pressed: bool) -> Color {
        basic::button(cx, b, hovered, pressed)
    }

    /// A text field's background and edge, before its text is drawn.
    fn text_field(&self, cx: &mut RenderCtx<'_>, b: Rect, focused: bool) {
        basic::text_field(cx, b, focused);
    }

    /// A check box (`b` is the box, `Metrics::indicator_size` square).
    fn check_box(&self, cx: &mut RenderCtx<'_>, b: Rect, checked: bool) {
        basic::check_box(cx, b, checked);
    }

    /// A radio button (`b` is the dot, `Metrics::indicator_size` square).
    fn radio(&self, cx: &mut RenderCtx<'_>, b: Rect, selected: bool) {
        basic::radio(cx, b, selected);
    }

    /// The size of a switch's track.
    fn switch_size(&self, _theme: &dyn Theme) -> Size {
        basic::SWITCH_SIZE
    }

    /// A switch: its track (`track`, [`switch_size`](Self::switch_size)) and knob.
    fn switch(&self, cx: &mut RenderCtx<'_>, track: Rect, on: bool) {
        basic::switch(cx, track, on);
    }

    /// A slider: the whole `track`, its `filled` part up to the value, and
    /// the thumb centred on `thumb` (`Metrics::thumb_radius`).
    fn slider(
        &self,
        cx: &mut RenderCtx<'_>,
        track: Rect,
        filled: Rect,
        thumb: Point,
        dragging: bool,
    ) {
        basic::slider(cx, track, filled, thumb, dragging);
    }

    /// The thickness of a progress bar across its length.
    fn progress_thickness(&self, _theme: &dyn Theme) -> f32 {
        basic::PROGRESS_THICKNESS
    }

    /// A progress bar: the track `b` and its `fill`, in the given colours
    /// (the theme's unless the app set its own).
    fn progress(
        &self,
        cx: &mut RenderCtx<'_>,
        b: Rect,
        fill: Rect,
        track: Color,
        fill_color: Color,
    ) {
        basic::progress(cx, b, fill, track, fill_color);
    }

    /// A drop-down's closed field with its arrow; returns the text colour.
    /// The chosen text starts `Metrics::control_pad_x`-ish from the left.
    fn dropdown(&self, cx: &mut RenderCtx<'_>, b: Rect, hovered: bool) -> Color {
        basic::dropdown(cx, b, hovered)
    }

    /// A popup panel (drop-down list, combo box list, menu), before its rows.
    fn popup(&self, cx: &mut RenderCtx<'_>, b: Rect) {
        basic::popup(cx, b);
    }

    /// A row of a popup panel; returns the row's text colour.
    fn popup_row(&self, cx: &mut RenderCtx<'_>, row: Rect, hovered: bool, selected: bool) -> Color {
        basic::popup_row(cx, row, hovered, selected)
    }

    /// A scroll bar: its `track` (none for a bar without one) and `thumb`.
    fn scrollbar(&self, cx: &mut RenderCtx<'_>, track: Option<Rect>, thumb: Rect) {
        basic::scrollbar(cx, track, thumb);
    }

    /// One tab of a tab bar (`tab` spans the bar's height, `bar` is the
    /// whole bar); returns its title colour.
    fn tab(&self, cx: &mut RenderCtx<'_>, tab: Rect, bar: Rect, selected: bool) -> Color {
        basic::tab(cx, tab, bar, selected)
    }

    /// The tab bar itself, painted after its tabs.
    fn tab_bar(&self, cx: &mut RenderCtx<'_>, bar: Rect) {
        basic::tab_bar(cx, bar);
    }

    /// The keyboard focus ring around the focused widget's bounds `b` (a
    /// control of `kind`), drawn above everything else. It must stay within
    /// [`FOCUS_RING_REACH`] outside `b`: that much is repainted when focus
    /// moves.
    fn focus_ring(&self, cx: &mut RenderCtx<'_>, b: Rect, kind: ControlKind) {
        let _ = kind;
        basic::focus_ring(cx, b);
    }
}

/// The look of the built-in themes: every [`Look`] default.
#[derive(Clone, Copy, Debug, Default)]
pub struct BasicLook;

impl Look for BasicLook {}
