// SPDX-License-Identifier: MIT OR Apache-2.0
//! ProgressBar — display-only widget for sensor levels, battery, task completion.

extern crate alloc;
use alloc::vec::Vec;
use core::cell::Cell;

use crate::canvas::Color;
use crate::dirty::DirtyRegion;
use crate::event::{Event, EventCx};
use crate::layout::{Constraints, Point, Rect, Size};
use crate::node::Node;
use crate::render_ctx::RenderCtx;
use crate::signal::SubscriptionHandle;
use crate::value::Value;

/// Orientation of the progress bar.
#[derive(Copy, Clone, PartialEq, Eq)]
pub enum Orientation {
    /// Fills left to right.
    Horizontal,
    /// Fills along the vertical axis.
    Vertical,
}

/// Read-only progress indicator driven by a `Signal<f32>` in `[0.0, 1.0]`.
///
/// Values outside `[0.0, 1.0]` are clamped at paint time.
/// Subscribes to the signal so the app runner repaints on change.
pub struct ProgressBar {
    /// Value signal in `[0.0, 1.0]`.
    pub(crate) value: Value<f32>,
    /// Track (background) color; `None` uses the theme's `slider_track`.
    pub(crate) track_color: Option<Color>,
    /// Fill (foreground) color; `None` uses the theme's `progress_fill`.
    pub(crate) fill_color: Option<Color>,
    /// Bar orientation.
    pub(crate) orientation: Orientation,
    /// Show a percentage label on top of the bar.
    pub(crate) show_label: bool,
    bounds: Rect,
    _sub: Cell<Option<SubscriptionHandle>>,
}

impl ProgressBar {
    /// A horizontal bar showing `value`, without a percentage label.
    pub fn new(value: impl Into<Value<f32>>) -> Self {
        Self {
            value: value.into(),
            track_color: None,
            fill_color: None,
            orientation: Orientation::Horizontal,
            show_label: false,
            bounds: Rect::ZERO,
            _sub: Cell::new(None),
        }
    }

    /// Set the fill color.
    pub fn color(mut self, fill: Color) -> Self {
        self.fill_color = Some(fill);
        self
    }

    /// Set the track (background) color.
    pub fn track(mut self, track: Color) -> Self {
        self.track_color = Some(track);
        self
    }

    /// Switch to vertical orientation.
    pub fn vertical(mut self) -> Self {
        self.orientation = Orientation::Vertical;
        self
    }

    /// Show a "XX%" label centered on the bar.
    pub fn show_label(mut self) -> Self {
        self.show_label = true;
        self
    }
}

impl Node for ProgressBar {
    fn layout(&mut self, constraints: Constraints, cx: &mut crate::layout::LayoutCx<'_>) -> Size {
        let thickness = cx.theme.look().progress_thickness(cx.theme);
        let size = match self.orientation {
            Orientation::Horizontal => constraints.constrain(Size {
                w: constraints.fill_w(120.0),
                h: thickness,
            }),
            Orientation::Vertical => constraints.constrain(Size {
                w: thickness,
                h: constraints.fill_h(120.0),
            }),
        };
        self.bounds = Rect::from_origin_size(constraints.origin, size);
        size
    }

    fn bounds(&self) -> Rect {
        self.bounds
    }

    fn translate(&mut self, d: crate::layout::Point) -> bool {
        self.bounds = self.bounds.offset(d.x, d.y);
        true
    }

    fn paint(&self, cx: &mut RenderCtx<'_>) {
        let v = self.value.get().clamp(0.0, 1.0);
        let b = self.bounds;

        let track = self.track_color.unwrap_or_else(|| cx.theme.slider_track());
        let fill_color = self.fill_color.unwrap_or_else(|| cx.theme.progress_fill());
        let fill = match self.orientation {
            Orientation::Horizontal => Rect {
                x: b.x,
                y: b.y,
                w: b.w * v,
                h: b.h,
            },
            Orientation::Vertical => {
                let fh = b.h * v;
                Rect {
                    x: b.x,
                    y: b.y + b.h - fh,
                    w: b.w,
                    h: fh,
                }
            }
        };
        let theme = cx.theme;
        theme.look().progress(cx, b, fill, track, fill_color);

        // Optional label: "XX%"
        if self.show_label {
            let pct = (v * 100.0) as u32;
            let label = format_pct(pct);
            let lx = b.x + b.w * 0.5 - cx.measure(&label) * 0.5;
            let ly = b.y + b.h * 0.5 - cx.line_height() * 0.5;
            let color = cx.theme.text_primary();
            cx.draw_text(Point::new(lx.max(b.x), ly.max(b.y)), &label, color);
        }
    }

    fn event(&mut self, _event: &Event, _cx: &EventCx<'_>) -> bool {
        false
    }

    fn collect_dirty_handles(&mut self, region: DirtyRegion) -> Vec<SubscriptionHandle> {
        let rect = self.bounds;
        let h = self.value.subscribe(move || {
            region.borrow_mut().mark(rect);
        });
        alloc::vec![h]
    }
}

/// Format a percentage as a short string without std — e.g. 87 → "87%".
fn format_pct(pct: u32) -> alloc::string::String {
    use alloc::string::String;
    let mut s = String::new();
    if pct >= 100 {
        s.push_str("100%");
    } else {
        let tens = pct / 10;
        let ones = pct % 10;
        if tens > 0 {
            s.push((b'0' + tens as u8) as char);
        }
        s.push((b'0' + ones as u8) as char);
        s.push('%');
    }
    s
}

#[cfg(test)]
mod tests {
    use super::ProgressBar;

    use crate::canvas::Color;
    use crate::signal::Signal;
    use crate::theme::{Theme, DARK_THEME, LIGHT_THEME};
    use crate::widgets::style::test_support::{fills, paint_node, text_color};

    #[test]
    fn track_fill_and_label_use_theme_tokens_unless_overridden() {
        for theme in [&LIGHT_THEME as &dyn Theme, &DARK_THEME] {
            let mut bar = ProgressBar::new(Signal::new(0.5)).show_label();
            let buf = paint_node(&mut bar, theme);
            let painted = fills(&buf);
            assert_eq!(painted[0].1, theme.slider_track());
            assert_eq!(painted[1].1, theme.progress_fill());
            assert_eq!(text_color(&buf, "50%"), Some(theme.text_primary()));

            let (fill, track) = (Color::rgb(0, 200, 0), Color::rgb(9, 9, 9));
            let mut bar = ProgressBar::new(Signal::new(0.5)).color(fill).track(track);
            let painted = fills(&paint_node(&mut bar, theme));
            assert_eq!(painted[0].1, track);
            assert_eq!(painted[1].1, fill);
        }
    }
}
