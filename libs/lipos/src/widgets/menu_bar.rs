// SPDX-License-Identifier: MIT OR Apache-2.0
//! `MenuBar` — menu titles along the top of a window, each opening its menu.

extern crate alloc;
use alloc::{rc::Rc, vec::Vec};
use core::cell::{Cell, RefCell};

use super::popup::{MenuPopup, Slot, Switch};
use super::Menu;
use crate::canvas::{Paint, Radii};
use crate::event::{Event, EventCx, KeyCode, MouseButton};
use crate::layout::{Constraints, Point, Rect, Size};
use crate::node::Node;
use crate::popup::Placement;
use crate::render_ctx::RenderCtx;

const TITLE_PAD: f32 = 10.0;

/// What the bar and its open menus share.
struct Bar {
    menus: Vec<Rc<Menu>>,
    titles: RefCell<Vec<Rect>>,
    /// The menu on screen; its popup clears it when it goes.
    open: Slot,
    /// The menu that closed last: a press on its own title closed it and must
    /// not open it again. Cleared by the next pointer move.
    just_closed: Slot,
}

impl Bar {
    fn show(self: &Rc<Self>, i: usize, cx: &EventCx<'_>) {
        let Some(title) = self.titles.borrow().get(i).copied() else {
            return;
        };
        let bar = self.clone();
        let switch: Switch = Rc::new(move |cx: &EventCx<'_>, dir: i32| {
            let n = bar.menus.len() as i32;
            if let Some(i) = bar.open.get() {
                cx.pop_overlay();
                bar.show((i as i32 + dir).rem_euclid(n) as usize, cx);
            }
        });
        let mut popup = MenuPopup::new(self.menus[i].clone(), 0, Some(switch));
        popup.set_parent(i, self.open.clone(), Some(self.just_closed.clone()));
        self.open.set(Some(i));
        cx.push_menu_at(title, Placement::Below, popup);
    }
}

/// A row of menu titles. A click on a title, or Down / Enter / Space while
/// the bar has the focus (Left / Right pick the title), opens its menu; in an
/// open menu Left / Right move to the neighbouring menu. The bar fills its
/// width. Menus are drawn by Lipos, not the system (no macOS global menu).
pub struct MenuBar {
    bar: Rc<Bar>,
    bounds: Rect,
    focused: Cell<Option<usize>>,
}

impl MenuBar {
    /// A bar with `menus`, left to right.
    pub fn new(menus: impl IntoIterator<Item = Menu>) -> Self {
        Self {
            bar: Rc::new(Bar {
                menus: menus.into_iter().map(Rc::new).collect(),
                titles: RefCell::new(Vec::new()),
                open: Rc::new(Cell::new(None)),
                just_closed: Rc::new(Cell::new(None)),
            }),
            bounds: Rect::ZERO,
            focused: Cell::new(None),
        }
    }
}

impl Node for MenuBar {
    fn layout(&mut self, constraints: Constraints, cx: &mut crate::layout::LayoutCx<'_>) -> Size {
        let h = cx.font.line_height() + 12.0;
        let origin = constraints.origin;
        let mut x = origin.x + 4.0;
        let mut titles = self.bar.titles.borrow_mut();
        titles.clear();
        for menu in &self.bar.menus {
            let w = cx.font.measure(&menu.title) + TITLE_PAD * 2.0;
            titles.push(Rect::new(x, origin.y + 2.0, w, h - 4.0));
            x += w;
        }
        let w = if constraints.max.w.is_finite() {
            constraints.max.w
        } else {
            x - origin.x
        };
        let size = constraints.constrain(Size::new(w, h));
        self.bounds = Rect::from_origin_size(origin, size);
        size
    }

    fn bounds(&self) -> Rect {
        self.bounds
    }

    fn paint(&self, cx: &mut RenderCtx<'_>) {
        let theme = cx.theme;
        cx.canvas.fill_rect(self.bounds, theme.surface());
        let y = self.bounds.y + self.bounds.h - 0.5;
        cx.canvas.draw_line(
            Point::new(self.bounds.x, y),
            Point::new(self.bounds.x + self.bounds.w, y),
            theme.divider(),
        );
        let line_h = cx.line_height();
        let lit = self.bar.open.get().or(self.focused.get());
        for (i, (title, menu)) in self
            .bar
            .titles
            .borrow()
            .iter()
            .zip(&self.bar.menus)
            .enumerate()
        {
            if lit == Some(i) {
                cx.canvas.fill_round_rect(
                    *title,
                    Radii::all(4.0),
                    &Paint::from(theme.button_hovered()),
                );
            }
            let ty = title.y + (title.h - line_h) * 0.5;
            cx.draw_text(
                Point::new(title.x + TITLE_PAD, ty),
                &menu.title,
                theme.text_primary(),
            );
        }
    }

    fn is_focusable(&self) -> bool {
        !self.bar.menus.is_empty()
    }

    fn event(&mut self, event: &Event, cx: &EventCx<'_>) -> bool {
        let hit = |p: Point| self.bar.titles.borrow().iter().position(|r| r.contains(p));
        match event {
            Event::MousePress {
                pos,
                button: MouseButton::Left,
            } => match hit(*pos) {
                Some(i) if self.bar.just_closed.take() == Some(i) => true,
                Some(i) => {
                    self.bar.show(i, cx);
                    cx.repaint(self.bounds);
                    true
                }
                None => false,
            },
            Event::MouseMove { .. } => {
                self.bar.just_closed.set(None);
                false
            }
            Event::Focus => {
                self.focused.set(Some(self.focused.get().unwrap_or(0)));
                cx.repaint(self.bounds);
                false
            }
            Event::Blur => {
                self.focused.set(None);
                cx.repaint(self.bounds);
                false
            }
            Event::KeyPress { key, .. } => {
                let n = self.bar.menus.len();
                let at = self.focused.get().unwrap_or(0);
                match key {
                    KeyCode::Left => self.focused.set(Some((at + n - 1) % n)),
                    KeyCode::Right => self.focused.set(Some((at + 1) % n)),
                    KeyCode::Down | KeyCode::Enter | KeyCode::Space => self.bar.show(at, cx),
                    _ => return false,
                }
                cx.repaint(self.bounds);
                true
            }
            _ => false,
        }
    }
}
