// SPDX-License-Identifier: MIT OR Apache-2.0
//! `ContextMenuArea` — opens a menu where its child is right-clicked.

extern crate alloc;
use alloc::{boxed::Box, rc::Rc};
use core::cell::Cell;

use super::popup::MenuPopup;
use super::Menu;
use crate::event::{Event, EventCx, KeyCode, MouseButton};
use crate::layout::{Constraints, Point, Rect, Size};
use crate::node::{IntoNode, Node};
use crate::popup::Placement;
use crate::render_ctx::RenderCtx;

/// Wraps `child` and opens `menu` at the pointer on a right click over it,
/// or at the child's top-left corner on Shift+F10 while the focus is inside
/// it. The menu takes the keys while open.
pub struct ContextMenuArea {
    child: Box<dyn Node>,
    menu: Rc<Menu>,
    pressed: Cell<bool>,
}

impl ContextMenuArea {
    /// `child` with `menu` as its context menu.
    pub fn new(child: impl IntoNode, menu: Menu) -> Self {
        Self {
            child: child.into_node(),
            menu: Rc::new(menu),
            pressed: Cell::new(false),
        }
    }

    fn open(&self, at: Point, cx: &EventCx<'_>) -> bool {
        let popup = MenuPopup::new(self.menu.clone(), 0, None);
        cx.push_menu_at(Rect::ZERO, Placement::At(at), popup);
        true
    }
}

impl Node for ContextMenuArea {
    fn layout(&mut self, constraints: Constraints, cx: &mut crate::layout::LayoutCx<'_>) -> Size {
        self.child.layout(constraints, cx)
    }

    fn measure(&mut self, constraints: Constraints, cx: &mut crate::layout::LayoutCx<'_>) -> Size {
        self.child.measure(constraints, cx)
    }

    fn bounds(&self) -> Rect {
        self.child.bounds()
    }

    fn paint(&self, cx: &mut RenderCtx<'_>) {
        self.child.paint(cx);
    }

    fn event(&mut self, event: &Event, cx: &EventCx<'_>) -> bool {
        let inside = |p: &Point| self.child.bounds().contains(*p);
        match event {
            Event::MousePress {
                pos,
                button: MouseButton::Right,
            } if inside(pos) => {
                self.pressed.set(true);
                true
            }
            Event::MouseRelease {
                pos,
                button: MouseButton::Right,
            } if self.pressed.replace(false) => inside(pos) && self.open(*pos, cx),
            _ => self.child.event(event, cx),
        }
    }

    fn unhandled_key(&mut self, event: &Event, cx: &EventCx<'_>) -> bool {
        match event {
            Event::KeyPress {
                key: KeyCode::F(10),
                modifiers,
            } if modifiers.shift => {
                let b = self.child.bounds();
                self.open(Point::new(b.x, b.y), cx)
            }
            _ => false,
        }
    }

    fn child_count(&self) -> usize {
        1
    }

    fn child(&self, index: usize) -> Option<&dyn Node> {
        (index == 0).then_some(&*self.child)
    }

    fn child_mut(&mut self, index: usize) -> Option<&mut dyn Node> {
        (index == 0).then_some(&mut *self.child)
    }
}
