// SPDX-License-Identifier: MIT OR Apache-2.0
//! Drop-down selector widget.
//!
//! Renders a labelled trigger button showing the selected value. When clicked,
//! a `DropdownPopup` is pushed as a popup overlay (`EventCx::push_popup`).
//! The popup lays out below (or above, if there is no room) the trigger button
//! and dismisses itself on item selection or outside click.
//!
//! # Usage
//!
//! ```rust
//! use lipos::prelude::*;
//!
//! let selected = Signal::new(String::from("Option A"));
//! let dd = Dropdown::new(
//!     selected.clone(),
//!     vec!["Option A".into(), "Option B".into(), "Option C".into()],
//! );
//! ```

extern crate alloc;
use crate::canvas::{Paint, Radii};
use alloc::{string::String, vec::Vec};
use core::cell::Cell;

use crate::dirty::DirtyRegion;
use crate::event::{Event, EventCx, MouseButton};
use crate::layout::{Constraints, Length, Point, Rect, Size};
use crate::node::Node;
use crate::render_ctx::RenderCtx;
use crate::signal::{Signal, SubscriptionHandle};
use lipos_raster::{CONTROL_RADIUS, PANEL_RADIUS};

/// Inset of popup row highlights from the panel edge.
const ROW_INSET: f32 = 2.0;

// ─── Dropdown ────────────────────────────────────────────────────────────────

/// Trigger widget for a drop-down selector.
///
/// Lays out as a fixed-height bar that shows the selected value and a
/// down-arrow indicator. A click pushes `DropdownPopup` as an overlay.
pub struct Dropdown {
    selected: Signal<String>,
    items: Vec<String>,
    bounds: Cell<Rect>,
    hovered: bool,
    /// Width (natural: 200 px).
    width: Length,
}

impl Dropdown {
    /// Width of the widget (default: Fixed(200.0)).
    pub fn width(mut self, width: impl Into<Length>) -> Self {
        self.width = width.into();
        self
    }

    /// Create a drop-down with the given reactive `selected` value and item list.
    pub fn new(selected: Signal<String>, items: Vec<String>) -> Self {
        Self {
            selected,
            items,
            bounds: Cell::new(Rect::ZERO),
            width: Length::Fixed(200.0),
            hovered: false,
        }
    }

    /// Open the popup under (or above) the trigger's current bounds.
    fn open_popup(&self, cx: &EventCx<'_>) {
        cx.push_popup(DropdownPopup::new(
            self.items.clone(),
            self.selected.clone(),
            self.bounds.get(),
        ));
    }
}

impl Node for Dropdown {
    fn layout(&mut self, constraints: Constraints, cx: &mut crate::layout::LayoutCx<'_>) -> Size {
        let w = self
            .width
            .resolve(constraints.max.w, 200.0)
            .min(constraints.max.w);
        let h = 36.0f32
            .max(cx.font.line_height() + 16.0)
            .min(constraints.max.h);
        self.bounds.set(Rect {
            x: constraints.origin.x,
            y: constraints.origin.y,
            w,
            h,
        });
        Size::new(w, h)
    }

    fn bounds(&self) -> Rect {
        self.bounds.get()
    }

    fn paint(&self, cx: &mut RenderCtx<'_>) {
        let b = self.bounds.get();
        let theme = cx.theme;
        let bg = if self.hovered {
            theme.button_hovered()
        } else {
            theme.button_normal()
        };
        cx.canvas
            .fill_round_rect(b, Radii::all(CONTROL_RADIUS as f32), &Paint::from(bg));
        cx.canvas.stroke_round_rect(
            b,
            Radii::all(CONTROL_RADIUS as f32),
            1.0,
            &Paint::from(theme.border()),
        );

        let text = self.selected.get();
        let y = b.y + (b.h - cx.line_height()) * 0.5;
        cx.draw_text(Point::new(b.x + 8.0, y), &text, theme.text_primary());

        // Down-arrow indicator (right-aligned).
        cx.draw_text(Point::new(b.x + b.w - 18.0, y), "v", theme.text_secondary());
    }

    fn event(&mut self, event: &Event, cx: &EventCx<'_>) -> bool {
        match event {
            // Hover never consumes: siblings must see the pointer leave them.
            Event::MouseMove { pos } => {
                let was = self.hovered;
                self.hovered = self.bounds.get().contains(*pos);
                if was != self.hovered {
                    cx.repaint(self.bounds.get());
                }
                false
            }
            Event::MousePress {
                pos,
                button: MouseButton::Left,
            } if self.bounds.get().contains(*pos) => {
                self.open_popup(cx);
                true
            }
            _ => false,
        }
    }

    fn collect_dirty_handles(&mut self, region: DirtyRegion) -> Vec<SubscriptionHandle> {
        let b = self.bounds.get();
        alloc::vec![self.selected.subscribe(move || {
            region.borrow_mut().mark(b);
        })]
    }
}

// ─── DropdownPopup ───────────────────────────────────────────────────────────

/// Popup list rendered as a non-blocking overlay below (or above) the trigger.
///
/// Selecting an item updates the `selected` signal and closes the popup; so
/// does a press outside it.
struct DropdownPopup {
    items: Vec<String>,
    selected: Signal<String>,
    anchor: Rect,
    bounds: Cell<Rect>,
    hovered: Option<usize>,
    item_height: f32,
}

impl DropdownPopup {
    fn new(items: Vec<String>, selected: Signal<String>, anchor: Rect) -> Self {
        Self {
            items,
            selected,
            anchor,
            bounds: Cell::new(Rect::ZERO),
            hovered: None,
            item_height: Self::ITEM_H,
        }
    }

    /// Item row height in pixels.
    const ITEM_H: f32 = 32.0;
    /// Maximum popup height before clipping.
    const MAX_H: f32 = 200.0;
}

impl Node for DropdownPopup {
    fn layout(&mut self, constraints: Constraints, cx: &mut crate::layout::LayoutCx<'_>) -> Size {
        self.item_height = Self::ITEM_H.max(cx.font.line_height() + 16.0);
        let item_h = self.item_height;
        let w = self.anchor.w;
        let h = (self.items.len() as f32 * item_h).min(Self::MAX_H);
        let x = self.anchor.x;
        // Prefer below; fall back to above when not enough room.
        let y = if self.anchor.y + self.anchor.h + h <= constraints.max.h {
            self.anchor.y + self.anchor.h
        } else {
            (self.anchor.y - h).max(0.0)
        };
        self.bounds.set(Rect { x, y, w, h });
        Size::new(w, h)
    }

    fn bounds(&self) -> Rect {
        self.bounds.get()
    }

    fn paint(&self, cx: &mut RenderCtx<'_>) {
        let b = self.bounds.get();
        let item_h = self.item_height;
        let current = self.selected.get();
        let theme = cx.theme;

        cx.canvas.fill_round_rect(
            b,
            Radii::all(PANEL_RADIUS as f32),
            &Paint::from(theme.surface()),
        );

        for (i, item) in self.items.iter().enumerate() {
            let iy = b.y + i as f32 * item_h;
            // Highlights sit 2 px inside the panel so they clear its rounded corners.
            let row = Rect {
                x: b.x + ROW_INSET,
                y: iy + ROW_INSET,
                w: b.w - ROW_INSET * 2.0,
                h: item_h - ROW_INSET * 2.0,
            };
            let fg = if self.hovered == Some(i) {
                cx.canvas.fill_round_rect(
                    row,
                    Radii::all(CONTROL_RADIUS as f32),
                    &Paint::from(theme.button_hovered()),
                );
                theme.text_primary()
            } else if item.as_str() == current.as_str() {
                cx.canvas.fill_round_rect(
                    row,
                    Radii::all(CONTROL_RADIUS as f32),
                    &Paint::from(theme.list_selected_bg()),
                );
                theme.list_selected_fg()
            } else {
                theme.text_primary()
            };
            let text_y = iy + (item_h - cx.line_height()) * 0.5;
            cx.draw_text(Point::new(b.x + 8.0, text_y), item, fg);
        }

        cx.canvas.stroke_round_rect(
            b,
            Radii::all(PANEL_RADIUS as f32),
            1.0,
            &Paint::from(theme.border()),
        );
    }

    fn event(&mut self, event: &Event, cx: &EventCx<'_>) -> bool {
        let item_h = self.item_height;
        let b = self.bounds.get();

        match event {
            Event::MouseMove { pos } => {
                let was = self.hovered;
                if b.contains(*pos) {
                    let idx = ((pos.y - b.y) / item_h) as usize;
                    self.hovered = if idx < self.items.len() {
                        Some(idx)
                    } else {
                        None
                    };
                } else {
                    self.hovered = None;
                }
                if was != self.hovered {
                    cx.repaint(b);
                }
                // Don't consume: non-blocking so root still sees moves.
                false
            }
            Event::MousePress {
                pos,
                button: MouseButton::Left,
            } if b.contains(*pos) => {
                true // inside popup — consume to prevent root from acting
            }
            Event::MouseRelease {
                pos,
                button: MouseButton::Left,
            } if b.contains(*pos) => {
                let idx = ((pos.y - b.y) / item_h) as usize;
                if idx < self.items.len() {
                    self.selected.set(self.items[idx].clone());
                }
                cx.pop_overlay();
                true
            }
            _ => false,
        }
    }

    fn collect_dirty_handles(&mut self, _region: DirtyRegion) -> Vec<SubscriptionHandle> {
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    extern crate alloc;

    use super::{Dropdown, DropdownPopup};
    use alloc::string::String;

    use crate::event::Event;
    use crate::layout::{Point, Rect};
    use crate::node::send;
    use crate::signal::Signal;
    use crate::theme::{Theme, DARK_THEME, LIGHT_THEME};
    use crate::widgets::style::test_support::{fills, paint_node, strokes, text_color};

    fn items() -> alloc::vec::Vec<String> {
        alloc::vec!["One".into(), "Two".into(), "Three".into()]
    }

    #[test]
    fn trigger_uses_theme_button_tokens() {
        for theme in [&LIGHT_THEME as &dyn Theme, &DARK_THEME] {
            let mut dd = Dropdown::new(Signal::new("Two".into()), items());
            let buf = paint_node(&mut dd, theme);
            let painted = fills(&buf);
            assert_eq!(painted[0].1, theme.button_normal());
            assert_eq!(strokes(&buf), [theme.border()]);
            assert_eq!(text_color(&buf, "Two"), Some(theme.text_primary()));
            assert_eq!(text_color(&buf, "v"), Some(theme.text_secondary()));
        }
    }

    #[test]
    fn popup_highlights_selection_and_hover_with_theme_tokens() {
        for theme in [&LIGHT_THEME as &dyn Theme, &DARK_THEME] {
            let mut popup = DropdownPopup::new(
                items(),
                Signal::new("Two".into()),
                Rect::new(0.0, 0.0, 120.0, 36.0),
            );
            let buf = paint_node(&mut popup, theme);
            let colors: alloc::vec::Vec<_> = fills(&buf).iter().map(|&(_, c)| c).collect();
            assert_eq!(colors, [theme.surface(), theme.list_selected_bg()]);
            assert_eq!(strokes(&buf), [theme.border()]);
            assert_eq!(text_color(&buf, "Two"), Some(theme.list_selected_fg()));
            assert_eq!(text_color(&buf, "One"), Some(theme.text_primary()));

            let row0 = popup.bounds.get();
            send(
                &mut popup,
                &Event::MouseMove {
                    pos: Point::new(row0.x + 4.0, row0.y + 4.0),
                },
            );
            let buf = paint_node(&mut popup, theme);
            assert_eq!(fills(&buf)[1].1, theme.button_hovered());
        }
    }
}
