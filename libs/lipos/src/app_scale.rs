// SPDX-License-Identifier: MIT OR Apache-2.0
//! The app's scale factor: physical pixels per logical pixel. Layout, paint
//! and input work in logical pixels; the surface, damage and pointer positions
//! from the platform are physical.

use super::App;
use crate::event::Event;
use crate::layout::{Point, Rect};

impl App {
    /// Physical pixels per logical pixel (a HiDPI display: 1.5, 2…). Every
    /// length (`padding: 8px`, text sizes, widget sizes) is logical; the app
    /// draws them `scale` times larger and divides pointer positions by it.
    /// Ignored unless finite and above zero; a change lays out and repaints
    /// everything.
    pub fn set_scale(&mut self, scale: f32) {
        if scale.is_finite() && scale > 0.0 && scale != self.scale {
            self.scale = scale;
            self.layout_dirty = true;
        }
    }

    /// Physical pixels per logical pixel; 1 unless [`set_scale`](Self::set_scale).
    pub fn scale(&self) -> f32 {
        self.scale
    }

    /// The surface size in logical pixels.
    pub(crate) fn logical_size(&self) -> (f32, f32) {
        let (w, h) = self.renderer.size();
        (w as f32 / self.scale, h as f32 / self.scale)
    }
}

/// `ev` with its position in logical pixels.
pub(crate) fn logical_event(ev: &Event, scale: f32) -> Event {
    let p = |pos: &Point| Point::new(pos.x / scale, pos.y / scale);
    match ev {
        Event::MouseMove { pos } => Event::MouseMove { pos: p(pos) },
        Event::MousePress { pos, button } => Event::MousePress {
            pos: p(pos),
            button: *button,
        },
        Event::MouseRelease { pos, button } => Event::MouseRelease {
            pos: p(pos),
            button: *button,
        },
        Event::Scroll {
            pos,
            delta_x,
            delta_y,
            unit,
        } => {
            // Pixel deltas arrive physical; lines are lines.
            let k = if *unit == crate::event::ScrollUnit::Pixels {
                1.0 / scale
            } else {
                1.0
            };
            Event::Scroll {
                pos: p(pos),
                delta_x: *delta_x * k,
                delta_y: *delta_y * k,
                unit: *unit,
            }
        }

        Event::FileHover { pos, paths } => Event::FileHover {
            pos: pos.as_ref().map(p),
            paths: paths.clone(),
        },
        Event::FileDrop { pos, paths } => Event::FileDrop {
            pos: pos.as_ref().map(p),
            paths: paths.clone(),
        },
        Event::TouchBegin { pos, finger_id } => Event::TouchBegin {
            pos: p(pos),
            finger_id: *finger_id,
        },
        Event::TouchMove { pos, finger_id } => Event::TouchMove {
            pos: p(pos),
            finger_id: *finger_id,
        },
        Event::TouchEnd { pos, finger_id } => Event::TouchEnd {
            pos: p(pos),
            finger_id: *finger_id,
        },
        other => other.clone(),
    }
}

/// `r` (logical) in physical pixels, grown outward to whole pixels.
pub(crate) fn physical_rect(r: Rect, scale: f32) -> Rect {
    if scale == 1.0 {
        return r;
    }
    let (x0, y0) = (libm::floorf(r.x * scale), libm::floorf(r.y * scale));
    let (x1, y1) = (
        libm::ceilf((r.x + r.w) * scale),
        libm::ceilf((r.y + r.h) * scale),
    );
    Rect::new(x0, y0, x1 - x0, y1 - y0)
}

#[cfg(test)]
mod tests {
    use crate::prelude::*;
    use crate::testing::Harness;

    fn pixel(frame: &[u8], width: u32, x: u32, y: u32) -> [u8; 4] {
        let o = ((y * width + x) * 4) as usize;
        [frame[o], frame[o + 1], frame[o + 2], frame[o + 3]]
    }

    #[test]
    fn lengths_are_logical_and_drawn_scale_times_larger() {
        let red = Color::rgb(255, 0, 0);
        let boxed = || crate::column![Decoration::new(Space::new(10.0, 6.0)).background(red)];
        let mut h = Harness::with_scale(boxed(), (60, 40), 2.0);
        let f = h.frame();
        let ink = pixel(&f, 60, 0, 0);
        assert_eq!(
            pixel(&f, 60, 19, 11),
            ink,
            "10×6 logical covers 20×12 physical"
        );
        assert_ne!(pixel(&f, 60, 20, 5), ink, "and no more");
        assert_ne!(pixel(&f, 60, 5, 12), ink);
    }

    #[test]
    fn pointer_positions_are_divided_by_the_scale() {
        let clicks = Signal::new(0);
        let c = clicks.clone();
        let ui = crate::column![
            Space::new(1.0, 50.0),
            crate::row![
                Space::new(100.0, 1.0),
                Button::new("Go").on_clicked(move || c.update(|n| *n += 1)),
            ],
        ];
        let mut h = Harness::with_scale(ui, (400, 200), 1.5);
        // Logical (105, 55) is inside the button; physical is 1.5 times that.
        h.click(157.5, 82.5);
        assert_eq!(clicks.value(), 1);
        // Physical (105, 55) is logical (70, 36.7): left of the button.
        h.click(105.0, 55.0);
        assert_eq!(clicks.value(), 1);
    }

    #[test]
    fn damage_is_reported_in_physical_pixels() {
        let damage_at = |scale: f32| {
            let ink = Signal::new(Color::rgb(0, 0, 0));
            let ui = crate::column![Space::new(1.0, 20.0), Text::new("a").color(&ink)];
            let mut h = Harness::with_scale(ui, (200, 100), scale);
            h.take_damage();
            ink.set(Color::rgb(255, 0, 0));
            h.frame();
            h.take_damage().expect("a recoloured label repaints")
        };
        let (one, two) = (damage_at(1.0), damage_at(2.0));
        assert_eq!((two.x, two.y), (one.x * 2, one.y * 2), "{one:?} {two:?}");
        assert!(
            two.w.abs_diff(one.w * 2) <= 1 && two.h.abs_diff(one.h * 2) <= 1,
            "{one:?} {two:?}"
        );
    }
}
