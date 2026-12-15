// SPDX-License-Identifier: MIT OR Apache-2.0
//! Button: a clickable label whose action runs on a click, Enter, its access
//! key or an assistive technology's click.

extern crate alloc;
use alloc::{boxed::Box, string::String};

use crate::event::{Event, EventCx, MouseButton};
use crate::layout::{Constraints, Point, Rect, Size};
use crate::node::Node;
use crate::render_ctx::RenderCtx;
use crate::text::{FontWeight, TextStyle};
use crate::value::Value;
use crate::widgets::mnemonic;

/// What a button does: given the event context and the button's bounds.
type Action = Box<dyn Fn(&EventCx<'_>, Rect)>;

/// Clickable button.
///
/// Its action runs synchronously, while the input is handled: on a completed
/// left click or tap (press and release on the button), Enter while it has
/// the focus, its access key, or an assistive technology's click.
pub struct Button {
    focus: Option<crate::FocusHandle>,
    pub(crate) label: Value<String>,
    action: Action,
    style: TextStyle,
    hovered: bool,
    pressed: bool,
    bounds: Rect,
}

impl Button {
    /// A button showing `label` (a constant or a signal to follow); [`on_clicked`](Self::on_clicked) sets what a
    /// click does.
    pub fn new(label: impl Into<Value<String>>) -> Self {
        Self {
            focus: None,
            label: label.into(),
            action: Box::new(|_, _| {}),
            style: TextStyle::default(),
            hovered: false,
            pressed: false,
            bounds: Rect::ZERO,
        }
    }

    /// What a completed click does, replacing any earlier action.
    pub fn on_clicked(mut self, f: impl Fn() + 'static) -> Self {
        self.action = Box::new(move |_, _| f());
        self
    }

    /// [`on_clicked`](Self::on_clicked) with the event context and the
    /// button's bounds: for an action that opens a modal
    /// ([`EventCx::push_modal`]), a popup beside the button
    /// ([`EventCx::push_popup_at`]), a toast, or uses the clipboard
    /// ([`EventCx::platform`]). The bounds are where the button is laid
    /// out: window coordinates, except inside a
    /// [`Transform`](crate::widgets::Transform), which moves only the
    /// drawing. Replaces any earlier action.
    pub fn on_clicked_cx(mut self, f: impl Fn(&EventCx<'_>, Rect) + 'static) -> Self {
        self.action = Box::new(f);
        self
    }

    /// Label size in pixels.
    pub fn font_size(mut self, px: f32) -> Self {
        self.style.size = Some(px);
        self
    }

    /// Label weight (the nearest face).
    pub fn font_weight(mut self, weight: FontWeight) -> Self {
        self.style.weight = weight;
        self
    }
}

impl Button {
    /// Let `handle.focus()` give this widget the keyboard focus.
    pub fn focus_handle(mut self, handle: &crate::FocusHandle) -> Self {
        self.focus = Some(handle.clone());
        self
    }
}

impl Node for Button {
    fn layout(&mut self, constraints: Constraints, cx: &mut crate::layout::LayoutCx<'_>) -> Size {
        let o = cx.font.options(&self.style);
        let m = cx.theme.metrics();
        let fonts = cx.font.fonts();
        let desired = Size {
            w: fonts
                .shape_spaced(
                    &mnemonic::parse(&self.label.get()).text,
                    o.font,
                    o.px,
                    o.letter_spacing,
                )
                .width
                + m.control_pad_x * 2.0,
            h: (fonts.line_height(o.font, o.px) + m.control_pad_y * 2.0).max(m.control_min_height),
        };
        let size = constraints.constrain(desired);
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
        let b = self.bounds;
        let theme = cx.theme;
        let text = theme.look().button(cx, b, self.hovered, self.pressed);

        let o = cx.font.options(&self.style);
        let label = mnemonic::parse(&self.label.get());
        let fonts = cx.font.fonts();
        let run = fonts.shape_spaced(&label.text, o.font, o.px, o.letter_spacing);
        let x = b.x + (b.w - run.width) * 0.5;
        let y = b.y + (b.h - run.line_height) * 0.5;
        let span = label
            .underline(|s| fonts.shape_spaced(s, o.font, o.px, o.letter_spacing).width)
            .filter(|_| cx.mnemonics_visible());
        cx.draw_run(Point::new(x, y), &run, text);
        if let Some(span) = span {
            let (a, b) = mnemonic::underline_at(Point::new(x, y), run.line_height, span);
            cx.canvas.draw_line(a, b, text);
        }
    }

    fn control_kind(&self) -> crate::theme::ControlKind {
        crate::theme::ControlKind::Button
    }

    fn is_focusable(&self) -> bool {
        true
    }

    fn take_focus_request(&mut self) -> bool {
        self.focus.as_ref().is_some_and(crate::FocusHandle::take)
    }

    fn collect_dirty_handles(
        &mut self,
        region: crate::dirty::DirtyRegion,
    ) -> alloc::vec::Vec<crate::signal::SubscriptionHandle> {
        let mut handles = self
            .focus
            .as_ref()
            .map_or_else(alloc::vec::Vec::new, |f| f.watch(&region));
        // A new label may change the button's width: lay out again.
        let bounds = self.bounds;
        handles.push(self.label.subscribe(move || {
            let mut region = region.borrow_mut();
            region.mark(bounds);
            region.request_layout();
        }));
        handles
    }

    fn accessibility(&self, node: &mut crate::access::AccessNode) {
        node.role = Some(crate::access::AccessRole::Button);
        node.label = mnemonic::parse(&self.label.get()).text;
        node.clickable = true;
    }

    fn activate(&mut self, cx: &EventCx<'_>) -> bool {
        (self.action)(cx, self.bounds);
        true
    }

    /// `&Save` as a label: Alt+S clicks it.
    fn activate_mnemonic(&mut self, key: char, cx: &EventCx<'_>) -> bool {
        mnemonic::parse(&self.label.get()).key == Some(key) && self.activate(cx)
    }

    fn event(&mut self, event: &Event, cx: &EventCx<'_>) -> bool {
        let before = (self.hovered, self.pressed);
        let consumed = match event {
            // Hover never consumes: the button the pointer left must see the move too.
            Event::MouseMove { pos } => {
                self.hovered = self.bounds.contains(*pos);
                false
            }
            Event::MousePress {
                pos,
                button: MouseButton::Left,
            } if self.bounds.contains(*pos) => {
                self.pressed = true;
                true
            }
            Event::MouseRelease {
                pos,
                button: MouseButton::Left,
            } => {
                let was_pressed = self.pressed;
                self.pressed = false;
                if was_pressed && self.bounds.contains(*pos) {
                    (self.action)(cx, self.bounds);
                    true
                } else {
                    false
                }
            }
            Event::TouchBegin { pos, .. } if self.bounds.contains(*pos) => {
                self.pressed = true;
                true
            }
            Event::TouchEnd { pos, .. } => {
                let was_pressed = self.pressed;
                self.pressed = false;
                if was_pressed && self.bounds.contains(*pos) {
                    (self.action)(cx, self.bounds);
                    true
                } else {
                    false
                }
            }
            _ => false,
        };
        if before != (self.hovered, self.pressed) {
            cx.repaint(self.bounds);
        }
        consumed
    }
}

#[cfg(test)]
#[path = "button_tests.rs"]
mod tests;
