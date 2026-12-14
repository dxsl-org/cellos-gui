// SPDX-License-Identifier: MIT OR Apache-2.0
//! Dialog overlay widget — blocking modal card with title, message, and buttons.
//!
//! Construct via `Dialog::alert` (single OK button) or `Dialog::confirm`
//! (Cancel + Confirm). Show one with `App::push_modal` or
//! `EventCx::push_modal`; a button runs its callback and then closes the dialog.
//!
//! # Event handling
//!
//! Because Dialog is pushed as a **blocking** overlay, `App` does not forward
//! events to the root widget while the dialog is visible. The dialog itself
//! consumes all events; clicks outside the dialog bounds also pop it.

extern crate alloc;
use crate::canvas::Paint;
use alloc::{boxed::Box, string::String, vec::Vec};
use core::cell::Cell;

use crate::dirty::DirtyRegion;
use crate::event::{Event, EventCx, MouseButton};
use crate::layout::{Constraints, Length, Point, Rect, Size};
use crate::node::Node;
use crate::render_ctx::RenderCtx;
use crate::signal::SubscriptionHandle;
use crate::theme::Elevation;
use crate::widgets::style;

// ─── DialogButton ────────────────────────────────────────────────────────────

struct DialogButton {
    label: String,
    is_primary: bool,
    /// Called on confirmed click (MouseRelease inside bounds after MousePress),
    /// before the dialog closes.
    action: Box<dyn Fn()>,
    bounds: Cell<Rect>,
    hovered: bool,
    pressed: bool,
}

// ─── Dialog ──────────────────────────────────────────────────────────────────

/// Blocking modal dialog.
///
/// Rendered as a centred card over a translucent scrim. The dialog lays itself
/// out during `App`'s layout pass, so its bounds are always screen-centred
/// regardless of the window size.
pub struct Dialog {
    title: String,
    message: String,
    buttons: Vec<DialogButton>,
    bounds: Cell<Rect>,
    /// Width of the card, at most the screen width minus 32 px.
    width: Length,
    /// Height of the card.
    height: Length,
}

impl Dialog {
    /// Width of the widget (default: Fixed(320.0)).
    pub fn width(mut self, width: impl Into<Length>) -> Self {
        self.width = width.into();
        self
    }

    /// Height of the widget (default: Fixed(160.0)).
    pub fn height(mut self, height: impl Into<Length>) -> Self {
        self.height = height.into();
        self
    }

    /// A dialog titled `title` with no message or buttons yet; add them
    /// with [`message`](Self::message), [`button`](Self::button) and
    /// [`primary_button`](Self::primary_button). Show it with `push_modal`.
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            message: String::new(),
            buttons: Vec::new(),
            bounds: Cell::new(Rect::ZERO),
            width: Length::Fixed(320.0),
            height: Length::Fixed(160.0),
        }
    }

    /// The body text.
    pub fn message(mut self, message: impl Into<String>) -> Self {
        self.message = message.into();
        self
    }

    /// Add a secondary button; `action` runs before the dialog closes.
    pub fn button(self, label: impl Into<String>, action: impl Fn() + 'static) -> Self {
        self.add_button(label.into(), false, Box::new(action))
    }

    /// Add the primary (accented) button; `action` runs before the dialog closes.
    pub fn primary_button(self, label: impl Into<String>, action: impl Fn() + 'static) -> Self {
        self.add_button(label.into(), true, Box::new(action))
    }

    fn add_button(mut self, label: String, is_primary: bool, action: Box<dyn Fn()>) -> Self {
        self.buttons.push(DialogButton {
            label,
            is_primary,
            action,
            bounds: Cell::new(Rect::ZERO),
            hovered: false,
            pressed: false,
        });
        self
    }

    /// An alert with one OK button; `on_ok` runs before it closes.
    pub fn alert(
        title: impl Into<String>,
        message: impl Into<String>,
        on_ok: impl Fn() + 'static,
    ) -> Self {
        Self::new(title)
            .message(message)
            .primary_button("OK", on_ok)
    }

    /// A confirmation with Cancel and Confirm; the chosen callback runs
    /// before it closes.
    pub fn confirm(
        title: impl Into<String>,
        message: impl Into<String>,
        on_confirm: impl Fn() + 'static,
        on_cancel: impl Fn() + 'static,
    ) -> Self {
        Self::new(title)
            .message(message)
            .button("Cancel", on_cancel)
            .primary_button("Confirm", on_confirm)
    }

    /// Hover and press flags of every button, packed two bits per button,
    /// so an event can tell whether the dialog's look changed.
    fn button_states(&self) -> u64 {
        self.buttons.iter().enumerate().fold(0, |acc, (i, b)| {
            acc | (u64::from(b.hovered) << (2 * i)) | (u64::from(b.pressed) << (2 * i + 1))
        })
    }
}

impl Node for Dialog {
    fn layout(&mut self, constraints: Constraints, _cx: &mut crate::layout::LayoutCx<'_>) -> Size {
        // Card: `width` × `height` (320×160 by default) centred on screen.
        let w = self
            .width
            .resolve(constraints.max.w, 320.0)
            .min(constraints.max.w - 32.0)
            .max(120.0);
        let h = self.height.resolve(constraints.max.h, 160.0);
        let x = constraints.origin.x + (constraints.max.w - w) / 2.0;
        let y = constraints.origin.y + (constraints.max.h - h) / 2.0;
        self.bounds.set(Rect { x, y, w, h });

        // Buttons: right-aligned row at bottom of card (12 px margin).
        let btn_w = 80.0f32;
        let btn_h = 32.0f32;
        let btn_y = y + h - btn_h - 12.0;
        let n = self.buttons.len() as f32;
        for (i, btn) in self.buttons.iter_mut().enumerate() {
            // Stack right-to-left: primary button is rightmost.
            let slot = n - 1.0 - i as f32;
            let btn_x = x + w - 12.0 - (slot + 1.0) * (btn_w + 8.0) + 8.0;
            btn.bounds.set(Rect {
                x: btn_x,
                y: btn_y,
                w: btn_w,
                h: btn_h,
            });
        }

        Size::new(w, h)
    }

    fn accessibility(&self, node: &mut crate::access::AccessNode) {
        use crate::access::{AccessNode, AccessRole};
        node.role = Some(AccessRole::Dialog);
        node.label.clone_from(&self.title);
        node.description.clone_from(&self.message);
        node.modal = true;
        node.parts = self
            .buttons
            .iter()
            .map(|b| {
                let mut part = AccessNode::new(AccessRole::Button, b.label.clone());
                part.bounds = b.bounds.get();
                part.clickable = true;
                part
            })
            .collect();
    }

    fn bounds(&self) -> Rect {
        self.bounds.get()
    }

    fn paint(&self, cx: &mut RenderCtx<'_>) {
        let b = self.bounds.get();
        let theme = cx.theme;
        let shape = theme.shape();
        let layer = theme.state_layer();

        // Raised panel with an outline.
        crate::theme::draw_elevation(cx, Elevation::Dialog, b, shape.panel());
        cx.canvas
            .fill_round_rect(b, shape.panel(), &Paint::from(theme.surface()));
        cx.canvas.stroke_round_rect(
            b,
            shape.panel(),
            shape.border_width,
            &Paint::from(theme.border()),
        );

        cx.draw_text(
            Point::new(b.x + 16.0, b.y + 16.0),
            &self.title,
            theme.text_primary(),
        );
        cx.draw_text(
            Point::new(b.x + 16.0, b.y + 48.0),
            &self.message,
            theme.text_secondary(),
        );

        for btn in &self.buttons {
            let bb = btn.bounds.get();
            let (bg, fg) = if btn.is_primary {
                let accent = theme.accent();
                let bg = if btn.pressed {
                    style::tint(theme, accent, layer.pressed)
                } else if btn.hovered {
                    style::tint(theme, accent, layer.hover)
                } else {
                    accent
                };
                (bg, style::text_on(theme, accent))
            } else {
                let bg = if btn.pressed {
                    theme.button_pressed()
                } else if btn.hovered {
                    theme.button_hovered()
                } else {
                    theme.button_normal()
                };
                (bg, theme.text_primary())
            };
            cx.canvas
                .fill_round_rect(bb, shape.control(), &Paint::from(bg));
            if !btn.is_primary {
                cx.canvas.stroke_round_rect(
                    bb,
                    shape.control(),
                    shape.border_width,
                    &Paint::from(theme.border()),
                );
            }

            let text_x = bb.x + (bb.w - cx.measure(&btn.label)) / 2.0;
            let text_y = bb.y + (bb.h - cx.line_height()) / 2.0;
            cx.draw_text(Point::new(text_x, text_y), &btn.label, fg);
        }
    }

    /// Blocking dialog: consume all events.
    ///
    /// Clicks outside the card dismiss the dialog. Button presses/releases
    /// are tracked to give visual feedback and trigger the action on release.
    fn event(&mut self, event: &Event, cx: &EventCx<'_>) -> bool {
        let before = self.button_states();
        if let Event::Access(crate::access::AccessRequest {
            action: crate::access::AccessAction::Click,
            part: Some(i),
        }) = event
        {
            if let Some(btn) = self.buttons.get(*i) {
                (btn.action)();
                cx.pop_overlay();
            }
            return true;
        }
        match event {
            Event::MouseMove { pos } => {
                for btn in &mut self.buttons {
                    btn.hovered = btn.bounds.get().contains(*pos);
                }
            }
            Event::MousePress {
                pos,
                button: MouseButton::Left,
            } => {
                if self.bounds.get().contains(*pos) {
                    for btn in &mut self.buttons {
                        if btn.bounds.get().contains(*pos) {
                            btn.pressed = true;
                        }
                    }
                } else {
                    // Click outside → dismiss.
                    cx.pop_overlay();
                }
            }
            Event::MouseRelease {
                pos,
                button: MouseButton::Left,
            } => {
                let mut clicked = None;
                for (i, btn) in self.buttons.iter_mut().enumerate() {
                    if btn.pressed && clicked.is_none() && btn.bounds.get().contains(*pos) {
                        clicked = Some(i);
                    }
                    btn.pressed = false;
                }
                if let Some(i) = clicked {
                    (self.buttons[i].action)();
                    cx.pop_overlay();
                }
            }
            _ => {}
        }
        if before != self.button_states() {
            cx.repaint(self.bounds.get());
        }
        // Blocking overlay: consume everything so nothing leaks to root.
        true
    }

    fn collect_dirty_handles(&mut self, _region: DirtyRegion) -> Vec<SubscriptionHandle> {
        Vec::new()
    }

    fn is_focusable(&self) -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::Dialog;

    use crate::event::Event;
    use crate::node::send;
    use crate::node::Node;
    use crate::theme::{Theme, DARK_THEME, LIGHT_THEME};
    use crate::widgets::style::test_support::{fills, paint_node, strokes, text_color};
    use crate::widgets::style::{text_on, tint};

    #[test]
    fn a_button_runs_its_callback_then_closes_the_dialog() {
        use crate::event::{Event, EventCx, MouseButton};
        use crate::overlay::{ActionQueue, OverlayAction};
        let fired = alloc::rc::Rc::new(core::cell::Cell::new(false));
        let f = fired.clone();
        let mut dialog = Dialog::alert("Saved", "Done", move || f.set(true));
        paint_node(&mut dialog, &LIGHT_THEME); // lays it out
        let ok = dialog.buttons[0].bounds.get();
        let pos = crate::layout::Point::new(ok.x + 4.0, ok.y + 4.0);
        let (region, actions) = (crate::dirty::DirtyRegion::default(), ActionQueue::default());
        let cx = EventCx::new(&region, &actions);
        let button = MouseButton::Left;
        dialog.event(&Event::MousePress { pos, button }, &cx);
        dialog.event(&Event::MouseRelease { pos, button }, &cx);
        assert!(fired.get());
        assert!(matches!(actions.borrow()[..], [OverlayAction::Pop]));
    }

    #[test]
    fn card_text_and_buttons_use_theme_tokens() {
        for theme in [&LIGHT_THEME as &dyn Theme, &DARK_THEME] {
            let mut dialog = Dialog::confirm("Delete?", "Gone for good", || {}, || {});
            let buf = paint_node(&mut dialog, theme);
            let painted = fills(&buf);
            assert_eq!(painted[0], (dialog.bounds(), theme.surface()));
            assert_eq!(painted[1].1, theme.button_normal());
            assert_eq!(painted[2].1, theme.accent());
            assert_eq!(painted.len(), 3);
            // Card outline, then the secondary button's outline.
            assert_eq!(strokes(&buf), [theme.border(); 2]);
            assert_eq!(text_color(&buf, "Delete?"), Some(theme.text_primary()));
            assert_eq!(
                text_color(&buf, "Gone for good"),
                Some(theme.text_secondary())
            );
            assert_eq!(text_color(&buf, "Cancel"), Some(theme.text_primary()));
            assert_eq!(
                text_color(&buf, "Confirm"),
                Some(text_on(theme, theme.accent()))
            );

            let confirm = dialog.buttons[1].bounds.get();
            send(
                &mut dialog,
                &Event::MouseMove {
                    pos: crate::layout::Point::new(confirm.x + 1.0, confirm.y + 1.0),
                },
            );
            let painted = fills(&paint_node(&mut dialog, theme));
            assert_eq!(
                painted[2].1,
                tint(theme, theme.accent(), theme.state_layer().hover)
            );
        }
    }
}
