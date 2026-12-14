// SPDX-License-Identifier: MIT OR Apache-2.0
//! [`Material`]: a Material 3 inspired design on the baseline colour scheme.
//! Pill buttons on tonal fills, state layers instead of colour swaps, filled
//! text fields with an active indicator, round marks and a thick tab line.

use lipos::layout::{Point, Rect, Size};
use lipos::node::RenderCtx;
use lipos::render::Color;
use lipos::theme::{ControlKind, Design, Look, SystemPalette, Theme};

use crate::skin::on;

mod look;
mod look_panels;
mod palette;
#[cfg(test)]
mod tests;

pub use palette::{MATERIAL_DARK, MATERIAL_LIGHT};

/// The Material design: [`MATERIAL_LIGHT`] for light and paper palettes,
/// [`MATERIAL_DARK`] for dark.
#[derive(Clone, Copy, Debug)]
pub struct Material;

/// The Material design, for `App::set_design`.
pub static MATERIAL: Material = Material;

impl Design for Material {
    fn name(&self) -> &'static str {
        "Material"
    }

    fn theme(&self, palette: SystemPalette) -> &'static dyn Theme {
        match palette {
            SystemPalette::Dark => &MATERIAL_DARK,
            _ => &MATERIAL_LIGHT,
        }
    }

    /// No: Material's colour roles come from one seed, and a system accent
    /// in place of `primary` alone clashes with its tonal containers.
    fn follows_system_accent(&self) -> bool {
        false
    }
}

/// How Material paints the controls: the scheme roles a [`Theme`] has no
/// colour for.
#[derive(Clone, Copy, Debug)]
pub struct MaterialLook {
    /// The scheme's primary, to tell whether a system accent replaced it.
    pub primary: Color,
    /// Content on primary: check marks, the on switch's knob.
    pub on_primary: Color,
    /// Label of the filled-tonal button.
    pub on_secondary_container: Color,
    /// The off switch's track.
    pub surface_container_highest: Color,
    /// The off switch's edge and knob, the outlined field's edge.
    pub outline: Color,
}

impl MaterialLook {
    /// Content on the theme's `accent`: on-primary while the accent is the
    /// scheme's primary, else black or white for a system accent.
    fn on_accent(&self, accent: Color) -> Color {
        if accent == self.primary {
            self.on_primary
        } else {
            on(accent)
        }
    }
}

impl Look for MaterialLook {
    fn button(&self, cx: &mut RenderCtx<'_>, b: Rect, hovered: bool, pressed: bool) -> Color {
        look::button(self, cx, b, hovered, pressed)
    }
    fn text_field(&self, cx: &mut RenderCtx<'_>, b: Rect, focused: bool) {
        look::text_field(cx, b, focused);
    }
    fn check_box(&self, cx: &mut RenderCtx<'_>, b: Rect, checked: bool) {
        look::check_box(self, cx, b, checked);
    }
    fn radio(&self, cx: &mut RenderCtx<'_>, b: Rect, selected: bool) {
        look::radio(cx, b, selected);
    }
    fn switch_size(&self, _theme: &dyn Theme) -> Size {
        look::SWITCH_SIZE
    }
    fn switch(&self, cx: &mut RenderCtx<'_>, track: Rect, on: bool) {
        look::switch(self, cx, track, on);
    }
    fn slider(
        &self,
        cx: &mut RenderCtx<'_>,
        track: Rect,
        filled: Rect,
        thumb: Point,
        dragging: bool,
    ) {
        look::slider(cx, track, filled, thumb, dragging);
    }
    fn progress_thickness(&self, _theme: &dyn Theme) -> f32 {
        look::PROGRESS_THICKNESS
    }
    fn progress(
        &self,
        cx: &mut RenderCtx<'_>,
        b: Rect,
        fill: Rect,
        track: Color,
        fill_color: Color,
    ) {
        look::progress(cx, b, fill, track, fill_color);
    }
    fn dropdown(&self, cx: &mut RenderCtx<'_>, b: Rect, hovered: bool) -> Color {
        look_panels::dropdown(cx, b, hovered)
    }
    fn popup(&self, cx: &mut RenderCtx<'_>, b: Rect) {
        look_panels::popup(cx, b);
    }
    fn popup_row(&self, cx: &mut RenderCtx<'_>, row: Rect, hovered: bool, selected: bool) -> Color {
        look_panels::popup_row(cx, row, hovered, selected)
    }
    fn scrollbar(&self, cx: &mut RenderCtx<'_>, track: Option<Rect>, thumb: Rect) {
        look_panels::scrollbar(cx, track, thumb);
    }
    fn tab(&self, cx: &mut RenderCtx<'_>, tab: Rect, bar: Rect, selected: bool) -> Color {
        look_panels::tab(cx, tab, bar, selected)
    }
    fn tab_bar(&self, cx: &mut RenderCtx<'_>, bar: Rect) {
        look_panels::tab_bar(cx, bar);
    }
    fn focus_ring(&self, cx: &mut RenderCtx<'_>, b: Rect, kind: ControlKind) {
        look_panels::focus_ring(cx, b, kind);
    }
}
