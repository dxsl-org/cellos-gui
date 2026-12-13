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
use crate::widgets::mnemonic::{self, Mnemonic};

const TITLE_PAD: f32 = 10.0;

/// Bind the shortcuts of `menu`'s items (and its submenus') in `shortcuts`.
fn bind(
    menu: &Menu,
    shortcuts: &crate::shortcuts::Shortcuts,
    ids: &mut Vec<crate::shortcuts::ShortcutId>,
) {
    for entry in &menu.entries {
        match entry {
            super::MenuEntry::Item(item) => {
                let (Some(combo), Some(run)) = (
                    crate::shortcuts::KeyCombo::parse(&item.shortcut),
                    &item.on_activate,
                ) else {
                    continue;
                };
                let (enabled, run) = (Rc::clone(&item.enabled), Rc::clone(run));
                ids.push(shortcuts.add_when(combo, move || *enabled.get(), move || run()));
            }
            super::MenuEntry::Submenu(sub) => bind(sub, shortcuts, ids),
            super::MenuEntry::Separator => {}
        }
    }
}

/// What the bar and its open menus share.
struct Bar {
    menus: Vec<Rc<Menu>>,
    /// The menus' titles without their `&` markers, and their access keys.
    labels: Vec<Mnemonic>,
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

/// A row of menu titles. A click on a title, Alt with its access key
/// (`&File`: Alt+F), or Down / Enter / Space while the bar has the focus
/// (Left / Right pick the title), opens its menu; in an open menu Left /
/// Right move to the neighbouring menu. While the bar is in the tree, its
/// items' [`shortcut`](super::MenuItem::shortcut)s run them from anywhere in
/// the window. The bar fills its width. Menus are drawn by Lipos, not the
/// system (no macOS global menu).
pub struct MenuBar {
    bar: Rc<Bar>,
    bounds: Rect,
    focused: Cell<Option<usize>>,
}

impl MenuBar {
    /// A bar with `menus`, left to right.
    pub fn new(menus: impl IntoIterator<Item = Menu>) -> Self {
        let menus: Vec<Rc<Menu>> = menus.into_iter().map(Rc::new).collect();
        Self {
            bar: Rc::new(Bar {
                labels: menus.iter().map(|m| mnemonic::parse(&m.title)).collect(),
                menus,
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
        for label in &self.bar.labels {
            let w = cx.font.measure(&label.text) + TITLE_PAD * 2.0;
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
        // The focused title is lit only after keyboard use (focus-visible).
        let focused = self.focused.get().filter(|_| cx.focus_visible());
        let lit = self.bar.open.get().or(focused);
        let underline = cx.mnemonics_visible();
        for (i, (title, label)) in self
            .bar
            .titles
            .borrow()
            .iter()
            .zip(&self.bar.labels)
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
            let at = Point::new(title.x + TITLE_PAD, ty);
            cx.draw_text(at, &label.text, theme.text_primary());
            let span = label
                .underline(|s| cx.font.measure(s))
                .filter(|_| underline);
            if let Some(span) = span {
                let (a, b) = mnemonic::underline_at(at, line_h, span);
                cx.canvas.draw_line(a, b, theme.text_primary());
            }
        }
    }

    fn is_focusable(&self) -> bool {
        !self.bar.menus.is_empty()
    }

    fn activate_mnemonic(&mut self, key: char, cx: &EventCx<'_>) -> bool {
        let Some(i) = self.bar.labels.iter().position(|l| l.key == Some(key)) else {
            return false;
        };
        if self.bar.open.get().is_some() {
            cx.pop_overlay();
        }
        self.bar.show(i, cx);
        cx.repaint(self.bounds);
        true
    }

    /// Binds the items' shortcuts for as long as the bar is subscribed.
    fn collect_dirty_handles(
        &mut self,
        region: crate::dirty::DirtyRegion,
    ) -> Vec<crate::signal::SubscriptionHandle> {
        let Some(shortcuts) = region.borrow().shortcuts() else {
            return Vec::new();
        };
        let mut ids = Vec::new();
        for menu in &self.bar.menus {
            bind(menu, &shortcuts, &mut ids);
        }
        if ids.is_empty() {
            return Vec::new();
        }
        alloc::vec![crate::signal::SubscriptionHandle::on_drop(move || {
            for id in ids {
                shortcuts.remove(id);
            }
        })]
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
