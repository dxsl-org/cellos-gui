// SPDX-License-Identifier: MIT OR Apache-2.0
//! Overlay enter and exit transitions: an overlay fades in and grows to its
//! size; a closed one fades out and shrinks, drawn but deaf, until done.
//! Their length is the theme's
//! [`overlay_transition_ms`](crate::Theme::overlay_transition_ms) (0: none).

extern crate alloc;
use alloc::boxed::Box;

use super::App;
use crate::canvas::LayerStyle;
use crate::layout::{Point, Rect};
use crate::math::Affine;
use crate::node::Node;
use crate::overlay::OverlayEntry;
use crate::render_ctx::RenderCtx;
use crate::theme::Theme;

/// A closed overlay still fading out.
pub(super) struct Fading {
    pub(super) widget: Box<dyn Node>,
    pub(super) blocking: bool,
    /// Milliseconds of the exit left, of `total_ms`.
    pub(super) left_ms: u32,
    pub(super) total_ms: u32,
}

impl Fading {
    /// How far in (1 to 0) it still is.
    pub(super) fn progress(&self) -> f32 {
        if self.total_ms == 0 {
            0.0
        } else {
            self.left_ms as f32 / self.total_ms as f32
        }
    }
}

impl App {
    /// The theme's overlay transition length.
    pub(super) fn transition_ms(&self) -> u32 {
        let system = self.palette.theme();
        let theme: &dyn Theme = match &self.theme {
            Some(theme) => &**theme,
            None => &system,
        };
        theme.overlay_transition_ms()
    }

    /// Take `entry` off the stack: its popup handle reports it closed now;
    /// it keeps being drawn while it fades out.
    pub(super) fn retire(&mut self, mut entry: OverlayEntry) {
        entry.owner = None;
        entry.widget.retired();
        self.layout_dirty = true;
        let ms = self.transition_ms();
        if ms > 0 {
            // What opened it (a menu bar) may change look anywhere.
            let (w, h) = self.logical_size();
            self.dirty_region.borrow_mut().mark_all(w, h);
            self.fading.push(Fading {
                widget: entry.widget,
                blocking: entry.blocking,
                left_ms: ms,
                total_ms: ms,
            });
        }
    }

    /// Pop the topmost overlay, fading it out.
    pub(super) fn pop_top(&mut self) {
        if let Some(entry) = self.overlays.pop() {
            self.retire(entry);
        }
    }

    /// Move the transitions on by `dt_ms`, repainting what they cover.
    pub(super) fn advance_motion(&mut self, dt_ms: u32) {
        let ms = self.transition_ms();
        let (w, h) = self.logical_size();
        let mut region = self.dirty_region.borrow_mut();
        // A modal's scrim covers the window; anything else its own area
        // (with what it paints past it).
        let mut repaint = |widget: &dyn Node, blocking: bool| {
            if blocking {
                region.mark_all(w, h);
            } else {
                region.mark(grown(widget));
            }
        };
        for entry in &mut self.overlays {
            if entry.age_ms < ms {
                entry.age_ms = entry.age_ms.saturating_add(dt_ms);
                repaint(&*entry.widget, entry.blocking);
            }
        }
        for f in &mut self.fading {
            f.left_ms = f.left_ms.saturating_sub(dt_ms);
            repaint(&*f.widget, f.blocking);
        }
        self.fading.retain(|f| f.left_ms > 0);
    }

    /// Whether a transition needs ticks.
    pub(super) fn motion_running(&self) -> bool {
        let ms = self.transition_ms();
        !self.fading.is_empty() || self.overlays.iter().any(|e| e.age_ms < ms)
    }
}

/// How far in (0 to 1) an overlay `age_ms` old is, with transitions of `ms`.
pub(super) fn progress(age_ms: u32, ms: u32) -> f32 {
    if ms == 0 {
        1.0
    } else {
        (age_ms as f32 / ms as f32).min(1.0)
    }
}

/// `widget`'s bounds and what it paints past them (a popup's shadow).
fn grown(widget: &dyn Node) -> Rect {
    let b = widget.bounds();
    let m = crate::tree::paint_overflow(widget);
    Rect::new(b.x - m, b.y - m, b.w + 2.0 * m, b.h + 2.0 * m)
}

/// Paint `widget` `p` of the way in: faded, and scaled from 96 % about its
/// center.
pub(super) fn paint_at(widget: &dyn Node, p: f32, cx: &mut RenderCtx<'_>) {
    if p >= 1.0 {
        return widget.paint(cx);
    }
    let b = grown(widget);
    let s = 0.96 + 0.04 * p;
    let style = LayerStyle {
        opacity: p,
        transform: Affine::scale(s, s).about(Point::new(b.x + b.w / 2.0, b.y + b.h / 2.0)),
    };
    let RenderCtx {
        canvas,
        font,
        theme,
        frame,
    } = cx;
    canvas.paint_layer(b, &style, &mut |canvas| {
        widget.paint(&mut RenderCtx {
            canvas,
            font,
            theme: *theme,
            frame: *frame,
        });
    });
}

#[cfg(test)]
impl App {
    /// The live overlays' bounds, bottom to top.
    pub(crate) fn overlay_rects(&self) -> alloc::vec::Vec<Rect> {
        self.overlays.iter().map(|e| e.widget.bounds()).collect()
    }

    /// How many closed overlays are still fading out.
    pub(crate) fn fading_count(&self) -> usize {
        self.fading.len()
    }
}
