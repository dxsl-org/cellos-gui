// SPDX-License-Identifier: MIT OR Apache-2.0
//! The drop shadow of a [`Decoration`](super::Decoration): Slint's
//! `drop-shadow-*` properties, painted under the box.

extern crate alloc;
use alloc::vec::Vec;

use crate::canvas::{BoxShadow, Color, Radii};
use crate::dirty::DirtyRegion;
use crate::layout::Rect;
use crate::render_ctx::RenderCtx;
use crate::signal::SubscriptionHandle;
use crate::value::Value;

/// Shadow settings; no color means no shadow.
pub(crate) struct ShadowLook {
    pub color: Option<Value<Color>>,
    pub blur: Value<f32>,
    pub offset_x: Value<f32>,
    pub offset_y: Value<f32>,
}

impl ShadowLook {
    pub(crate) fn none() -> Self {
        Self {
            color: None,
            blur: Value::constant(0.0),
            offset_x: Value::constant(0.0),
            offset_y: Value::constant(0.0),
        }
    }

    /// Paint the shadow of the box `b` with `radii`, if it shows.
    pub(crate) fn paint(&self, b: Rect, radii: Radii, cx: &mut RenderCtx<'_>) {
        let Some(color) = &self.color else {
            return;
        };
        let shadow = BoxShadow {
            color: *color.get(),
            blur: *self.blur.get(),
            offset_x: *self.offset_x.get(),
            offset_y: *self.offset_y.get(),
        }
        .clamped();
        if shadow.is_visible() {
            cx.canvas.draw_shadow(b, radii, &shadow);
        }
    }

    /// How far past its box the shadow can paint (0 without one).
    pub(crate) fn overflow(&self) -> f32 {
        if self.color.is_some() {
            BoxShadow::REACH
        } else {
            0.0
        }
    }

    /// `bounds`, grown by the farthest a shadow reaches when there is one.
    pub(crate) fn area(&self, bounds: Rect) -> Rect {
        if self.color.is_none() {
            return bounds;
        }
        let reach = BoxShadow::REACH;
        Rect::new(
            bounds.x - reach,
            bounds.y - reach,
            bounds.w + 2.0 * reach,
            bounds.h + 2.0 * reach,
        )
    }

    /// Repaint `area` (from [`area`](Self::area)) when the shadow changes.
    pub(crate) fn watch(&self, area: Rect, region: &DirtyRegion) -> Vec<SubscriptionHandle> {
        let Some(color) = &self.color else {
            return Vec::new();
        };
        let mark = || {
            let region = region.clone();
            move || region.borrow_mut().mark(area)
        };
        alloc::vec![
            color.subscribe(mark()),
            self.blur.subscribe(mark()),
            self.offset_x.subscribe(mark()),
            self.offset_y.subscribe(mark()),
        ]
    }
}
