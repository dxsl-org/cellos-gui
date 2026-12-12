// SPDX-License-Identifier: MIT OR Apache-2.0
//! Slider — drag widget for a number in a range (speed, gain, threshold),
//! horizontal or vertical.

extern crate alloc;
use alloc::boxed::Box;
use alloc::vec::Vec;
use core::cell::Cell;

use crate::dirty::DirtyRegion;
use crate::event::{Event, EventCx, KeyCode, MouseButton};
use crate::layout::{Constraints, Length, Point, Rect, Size};
use crate::node::Node;
use crate::render_ctx::RenderCtx;
use crate::signal::SubscriptionHandle;
use crate::value::Value;

const NATURAL: f32 = 120.0; // along the track when the length is `shrink`

/// A number in `[minimum, maximum]` (default `[0.0, 1.0]`), set by dragging,
/// clicking the track or the keys (arrows by one step, Page Up/Down by ten,
/// Home/End to the ends). With a `step` the value snaps to
/// `minimum + k * step`.
///
/// The signal is readable from outside; `on_changed` fires on every change
/// the user makes. Supports both mouse and touch input.
pub struct Slider {
    focus: Option<crate::FocusHandle>,
    pub(crate) value: Value<f32>,
    on_change: Option<Box<dyn Fn(f32)>>,
    minimum: f32,
    maximum: f32,
    step: f32,
    vertical: bool,
    dragging: Cell<bool>,
    /// Bounds cached from the last `layout()` call, used in `event()`.
    bounds_cache: Cell<Rect>,
    /// Thumb half-size from the theme at the last `layout()`.
    thumb_r: f32,
    width: Length,
    height: Length,
}

impl Slider {
    /// A horizontal slider filling its width, bound to `value` in `[0.0, 1.0]`.
    pub fn new(value: impl Into<Value<f32>>) -> Self {
        Self {
            focus: None,
            value: value.into(),
            on_change: None,
            minimum: 0.0,
            maximum: 1.0,
            step: 0.0,
            vertical: false,
            dragging: Cell::new(false),
            bounds_cache: Cell::new(Rect::ZERO),
            thumb_r: crate::theme::Metrics::DEFAULT.thumb_radius,
            width: Length::Fill,
            height: Length::Fill,
        }
    }

    /// The smallest value (default 0).
    pub fn minimum(mut self, minimum: f32) -> Self {
        self.minimum = minimum;
        self
    }

    /// The largest value (default 1).
    pub fn maximum(mut self, maximum: f32) -> Self {
        self.maximum = maximum;
        self
    }

    /// Snap to multiples of `step` from the minimum (0: no snapping; the keys
    /// then move by a hundredth of the range).
    pub fn step(mut self, step: f32) -> Self {
        self.step = step.max(0.0);
        self
    }

    /// Run bottom (minimum) to top (maximum), filling the height.
    pub fn vertical(mut self) -> Self {
        self.vertical = true;
        self
    }

    /// Width of a horizontal slider (default: fill).
    pub fn width(mut self, width: impl Into<Length>) -> Self {
        self.width = width.into();
        self
    }

    /// Height of a vertical slider (default: fill).
    pub fn height(mut self, height: impl Into<Length>) -> Self {
        self.height = height.into();
        self
    }

    /// Register a callback fired with the new value on every user change.
    pub fn on_changed(mut self, f: impl Fn(f32) + 'static) -> Self {
        self.on_change = Some(Box::new(f));
        self
    }

    /// Let `handle.focus()` give this widget the keyboard focus.
    pub fn focus_handle(mut self, handle: &crate::FocusHandle) -> Self {
        self.focus = Some(handle.clone());
        self
    }

    fn span(&self) -> f32 {
        (self.maximum - self.minimum).max(0.0)
    }

    /// `v` snapped to the step and clamped to the range.
    fn fit(&self, v: f32) -> f32 {
        let v = if self.step > 0.0 {
            self.minimum + crate::math::round((v - self.minimum) / self.step) as f32 * self.step
        } else {
            v
        };
        v.clamp(self.minimum, self.minimum + self.span())
    }

    /// Where `v` sits along the track, 0 at the minimum, 1 at the maximum.
    fn fraction(&self, v: f32) -> f32 {
        if self.span() > 0.0 {
            ((v - self.minimum) / self.span()).clamp(0.0, 1.0)
        } else {
            0.0
        }
    }

    /// The track inside `b`: (start, length) along the slider's axis.
    fn track(&self, b: Rect) -> (f32, f32) {
        let r = self.thumb_r;
        if self.vertical {
            (b.y + r, (b.h - r * 2.0).max(1.0))
        } else {
            (b.x + r, (b.w - r * 2.0).max(1.0))
        }
    }

    fn at(&self, pos: Point) -> f32 {
        let (start, len) = self.track(self.bounds_cache.get());
        let t = if self.vertical {
            1.0 - (pos.y - start) / len
        } else {
            (pos.x - start) / len
        };
        self.minimum + t.clamp(0.0, 1.0) * self.span()
    }

    /// Set the value the user chose; `true` (the event is used) either way.
    fn choose(&self, v: f32) -> bool {
        let v = self.fit(v);
        if v != *self.value.get() {
            self.value.set(v);
            if let Some(cb) = &self.on_change {
                cb(v);
            }
        }
        true
    }

    fn key_step(&self) -> f32 {
        if self.step > 0.0 {
            self.step
        } else {
            self.span() / 100.0
        }
    }

    fn key(&self, key: KeyCode) -> Option<f32> {
        let v = *self.value.get();
        let s = self.key_step();
        Some(match key {
            KeyCode::Left | KeyCode::Down => v - s,
            KeyCode::Right | KeyCode::Up => v + s,
            KeyCode::PageDown => v - s * 10.0,
            KeyCode::PageUp => v + s * 10.0,
            KeyCode::Home => self.minimum,
            KeyCode::End => self.maximum,
            _ => return None,
        })
    }
}

impl Node for Slider {
    fn layout(&mut self, constraints: Constraints, cx: &mut crate::layout::LayoutCx<'_>) -> Size {
        let m = cx.theme.metrics();
        self.thumb_r = m.thumb_radius;
        // Across the track: room for the thumb with some headroom.
        let thickness = m.row_height.max(m.thumb_radius * 2.0);
        let size = constraints.constrain(if self.vertical {
            Size::new(thickness, self.height.resolve(constraints.max.h, NATURAL))
        } else {
            Size::new(self.width.resolve(constraints.max.w, NATURAL), thickness)
        });
        self.bounds_cache
            .set(Rect::from_origin_size(constraints.origin, size));
        size
    }

    fn bounds(&self) -> Rect {
        self.bounds_cache.get()
    }

    fn paint(&self, cx: &mut RenderCtx<'_>) {
        let b = self.bounds_cache.get();
        let (start, len) = self.track(b);
        let t = self.fraction(*self.value.get());
        let track_h = cx.theme.metrics().track_thickness;
        let half = track_h * 0.5;
        // (track, filled part, thumb centre) along the axis.
        let (track, filled, centre) = if self.vertical {
            let cx_ = b.x + b.w * 0.5;
            let track = Rect::new(cx_ - half, start, track_h, len);
            let fill_h = len * t;
            let filled = Rect::new(cx_ - half, start + len - fill_h, track_h, fill_h);
            (track, filled, Point::new(cx_, start + len - fill_h))
        } else {
            let cy = b.y + b.h * 0.5;
            let track = Rect::new(start, cy - half, len, track_h);
            let filled = Rect::new(start, cy - half, len * t, track_h);
            (track, filled, Point::new(start + len * t, cy))
        };
        cx.canvas.fill_rect(track, cx.theme.slider_track());
        if filled.w > 0.0 && filled.h > 0.0 {
            cx.canvas.fill_rect(filled, cx.theme.accent());
        }

        // Thumb — a small square (no trig needed) with a thin border.
        let r = self.thumb_r;
        let thumb = Rect::new(centre.x - r, centre.y - r, r * 2.0, r * 2.0);
        let thumb_color = if self.dragging.get() {
            cx.theme.button_pressed()
        } else {
            cx.theme.accent()
        };
        cx.canvas.fill_rect(thumb, thumb_color);
        let border = cx.theme.border();
        let (l, t_, r, bt) = (thumb.x, thumb.y, thumb.x + thumb.w, thumb.y + thumb.h);
        for (a, z) in [
            (Point::new(l, t_), Point::new(r, t_)),
            (Point::new(r, t_), Point::new(r, bt)),
            (Point::new(r, bt), Point::new(l, bt)),
            (Point::new(l, bt), Point::new(l, t_)),
        ] {
            cx.canvas.draw_line(a, z, border);
        }
    }

    fn is_focusable(&self) -> bool {
        true
    }

    fn take_focus_request(&mut self) -> bool {
        self.focus.as_ref().is_some_and(crate::FocusHandle::take)
    }

    fn event(&mut self, event: &Event, cx: &EventCx<'_>) -> bool {
        let b = self.bounds_cache.get();
        let was_dragging = self.dragging.get();
        let consumed = match event {
            Event::MousePress {
                pos,
                button: MouseButton::Left,
            }
            | Event::TouchBegin { pos, finger_id: 0 }
                if b.contains(*pos) =>
            {
                self.dragging.set(true);
                self.choose(self.at(*pos))
            }
            Event::MouseMove { pos } | Event::TouchMove { pos, finger_id: 0 }
                if self.dragging.get() =>
            {
                self.choose(self.at(*pos))
            }
            Event::MouseRelease { .. } | Event::TouchEnd { finger_id: 0, .. } => {
                self.dragging.set(false);
                false
            }
            Event::KeyPress { key, .. } => self.key(*key).is_some_and(|v| self.choose(v)),
            _ => false,
        };
        // The thumb colour follows the drag state; value changes repaint
        // through the value signal.
        if was_dragging != self.dragging.get() {
            cx.repaint(b);
        }
        consumed
    }

    fn collect_dirty_handles(&mut self, region: DirtyRegion) -> Vec<SubscriptionHandle> {
        let mut handles = self
            .focus
            .as_ref()
            .map_or_else(Vec::new, |f| f.watch(&region));
        let bounds = self.bounds_cache.get();
        let h = self.value.subscribe(move || {
            region.borrow_mut().mark(bounds);
        });
        handles.push(h);
        handles
    }
}

#[cfg(test)]
#[path = "slider_tests.rs"]
mod tests;
