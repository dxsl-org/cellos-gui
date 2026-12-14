// SPDX-License-Identifier: MIT OR Apache-2.0
//! The open menu: rows on a panel, driven by the pointer and the keys.

extern crate alloc;
use alloc::{rc::Rc, vec::Vec};
use core::cell::Cell;

use super::{Menu, MenuEntry};
use crate::event::{Event, EventCx, KeyCode, MouseButton};
use crate::layout::{Constraints, Point, Rect, Size};
use crate::node::Node;
use crate::popup::Placement;
use crate::render_ctx::RenderCtx;
use crate::widgets::mnemonic;

const SEPARATOR_H: f32 = 9.0;
const MIN_W: f32 = 160.0;
/// Room left of a title for a check mark.
const MARK_W: f32 = 22.0;
const SHORTCUT_GAP: f32 = 24.0;

/// Moves to the neighbouring menu of a [`MenuBar`](super::MenuBar):
/// `-1` left, `1` right.
pub(crate) type Switch = Rc<dyn Fn(&EventCx<'_>, i32)>;

pub(crate) struct MenuPopup {
    menu: Rc<Menu>,
    /// Menus open below this one (0: the first).
    depth: usize,
    switch: Option<Switch>,
    rows: Vec<Rect>,
    bounds: Rect,
    current: Cell<Option<usize>>,
    /// The submenu row whose menu is open; the submenu clears it when it goes.
    open: Slot,
    /// This menu's row in what opened it, and that one's `open`.
    parent: Option<(usize, Slot)>,
    /// Told this menu's row when it goes (a menu bar's title).
    closed: Option<Slot>,
}

/// A row index shared between a menu and what opened it.
pub(crate) type Slot = Rc<Cell<Option<usize>>>;

impl MenuPopup {
    /// Tell what opened this menu that it closed (once).
    fn release(&mut self) {
        if let Some((row, open)) = self.parent.take() {
            if open.get() == Some(row) {
                open.set(None);
            }
            if let Some(closed) = &self.closed {
                closed.set(Some(row));
            }
        }
    }
}

impl Drop for MenuPopup {
    fn drop(&mut self) {
        self.release();
    }
}

impl MenuPopup {
    pub(crate) fn new(menu: Rc<Menu>, depth: usize, switch: Option<Switch>) -> Self {
        Self {
            menu,
            depth,
            switch,
            rows: Vec::new(),
            bounds: Rect::ZERO,
            current: Cell::new(None),
            open: Rc::new(Cell::new(None)),
            parent: None,
            closed: None,
        }
    }

    /// Opened from row `row` of something whose `open` holds it while it is on
    /// screen; `closed` (if any) gets `row` when it goes.
    pub(crate) fn set_parent(&mut self, row: usize, open: Slot, closed: Option<Slot>) {
        self.parent = Some((row, open));
        self.closed = closed;
    }

    /// Row `i`'s title as written (with any `&` marker).
    fn title(&self, i: usize) -> &str {
        match &self.menu.entries[i] {
            MenuEntry::Item(item) => &item.title,
            MenuEntry::Submenu(m) => &m.title,
            MenuEntry::Separator => "",
        }
    }

    fn selectable(&self, i: usize) -> bool {
        match &self.menu.entries[i] {
            MenuEntry::Item(item) => *item.enabled.get(),
            MenuEntry::Submenu(_) => true,
            MenuEntry::Separator => false,
        }
    }

    /// The next selectable row from `from` in direction `dir`, wrapping.
    fn step(&self, from: Option<usize>, dir: isize) -> Option<usize> {
        let n = self.rows.len() as isize;
        let mut i = from.map_or(if dir > 0 { -1 } else { n }, |i| i as isize);
        for _ in 0..n {
            i = (i + dir).rem_euclid(n);
            if self.selectable(i as usize) {
                return Some(i as usize);
            }
        }
        None
    }

    /// Close every level of this menu.
    fn close_all(&self, cx: &EventCx<'_>) {
        for _ in 0..=self.depth {
            cx.pop_overlay();
        }
    }

    /// Choose row `i`: run an item, or open a submenu.
    fn choose(&self, i: usize, cx: &EventCx<'_>) -> bool {
        if !self.selectable(i) {
            return true;
        }
        match &self.menu.entries[i] {
            MenuEntry::Item(item) => {
                self.close_all(cx);
                if let Some(f) = &item.on_activate {
                    f();
                }
            }
            MenuEntry::Submenu(menu) => self.open_sub(i, menu.clone(), cx),
            MenuEntry::Separator => {}
        }
        true
    }

    fn open_sub(&self, i: usize, menu: Rc<Menu>, cx: &EventCx<'_>) {
        match self.open.get() {
            Some(j) if j == i => return,
            // Another submenu is open: it goes first.
            Some(_) => cx.pop_overlay(),
            None => {}
        }
        self.open.set(Some(i));
        let mut sub = MenuPopup::new(menu, self.depth + 1, None);
        sub.set_parent(i, self.open.clone(), None);
        cx.push_menu_at(self.rows[i], Placement::Right, sub);
    }

    fn select(&self, i: Option<usize>, cx: &EventCx<'_>) {
        if self.current.replace(i) != i {
            cx.repaint(self.bounds);
        }
    }
}

impl Node for MenuPopup {
    /// Closed but maybe fading out: the menu bar may open menus again now.
    fn retired(&mut self) {
        self.release();
    }

    fn layout(&mut self, constraints: Constraints, cx: &mut crate::layout::LayoutCx<'_>) -> Size {
        let row_h = (cx.font.line_height() + 10.0).max(28.0);
        let pad = cx.theme.metrics().popup_pad;
        let mut w = MIN_W;
        for entry in &self.menu.entries {
            let (title, shortcut) = match entry {
                MenuEntry::Item(item) => (item.title.as_str(), item.shortcut.as_str()),
                MenuEntry::Submenu(m) => (m.title.as_str(), "›"),
                MenuEntry::Separator => continue,
            };
            let keys = if shortcut.is_empty() {
                0.0
            } else {
                SHORTCUT_GAP + cx.font.measure(shortcut)
            };
            let title = mnemonic::parse(title).text;
            w = w.max(MARK_W + cx.font.measure(&title) + keys + 12.0 + pad * 2.0);
        }
        let origin = constraints.origin;
        self.rows.clear();
        let mut y = origin.y + pad;
        for entry in &self.menu.entries {
            let h = match entry {
                MenuEntry::Separator => SEPARATOR_H,
                _ => row_h,
            };
            self.rows
                .push(Rect::new(origin.x + pad, y, w - pad * 2.0, h));
            y += h;
        }
        let size = Size::new(w, y + pad - origin.y);
        self.bounds = Rect::from_origin_size(origin, size);
        size
    }

    fn accessibility(&self, node: &mut crate::access::AccessNode) {
        node.role = Some(crate::access::AccessRole::Menu);
        node.label = mnemonic::parse(&self.menu.title).text;
        node.parts = self
            .menu
            .entries
            .iter()
            .zip(&self.rows)
            .enumerate()
            .map(|(i, (entry, row))| {
                let mut part = super::describe(entry);
                part.bounds = *row;
                part.selected = Some(self.current.get() == Some(i));
                if let MenuEntry::Submenu(_) = entry {
                    part.expanded = Some(self.open.get() == Some(i));
                }
                part
            })
            .collect();
    }

    fn bounds(&self) -> Rect {
        self.bounds
    }

    fn paint(&self, cx: &mut RenderCtx<'_>) {
        let theme = cx.theme;
        let look = theme.look();
        look.popup(cx, self.bounds);
        let line_h = cx.line_height();
        for (i, (row, entry)) in self.rows.iter().zip(&self.menu.entries).enumerate() {
            let (title, right, checked, enabled) = match entry {
                MenuEntry::Separator => {
                    let y = row.y + row.h * 0.5;
                    cx.canvas.draw_line(
                        Point::new(row.x + 4.0, y),
                        Point::new(row.x + row.w - 4.0, y),
                        theme.divider(),
                    );
                    continue;
                }
                MenuEntry::Item(item) => (
                    item.title.as_str(),
                    item.shortcut.as_str(),
                    item.checked.as_ref().is_some_and(|c| *c.get()),
                    *item.enabled.get(),
                ),
                MenuEntry::Submenu(m) => (m.title.as_str(), "›", false, true),
            };
            let hovered = self.current.get() == Some(i) || self.open.get() == Some(i);
            let row_color = look.popup_row(cx, *row, hovered, false);
            let color = if enabled {
                row_color
            } else {
                theme.text_secondary()
            };
            let ty = row.y + (row.h - line_h) * 0.5;
            if checked {
                cx.draw_text(Point::new(row.x + 6.0, ty), "✓", color);
            }
            // Access keys are always underlined in an open menu.
            let label = mnemonic::parse(title);
            let at = Point::new(row.x + MARK_W, ty);
            cx.draw_text(at, &label.text, color);
            if let Some(span) = label.underline(|s| cx.font.measure(s)) {
                let (a, b) = mnemonic::underline_at(at, line_h, span);
                cx.canvas.draw_line(a, b, color);
            }
            if !right.is_empty() {
                let w = cx.measure(right);
                cx.draw_text(
                    Point::new(row.x + row.w - 8.0 - w, ty),
                    right,
                    theme.text_secondary(),
                );
            }
        }
    }

    fn event(&mut self, event: &Event, cx: &EventCx<'_>) -> bool {
        let row_at = |p: Point| self.rows.iter().position(|r| r.contains(p));
        if let Event::Access(crate::access::AccessRequest {
            action: crate::access::AccessAction::Click,
            part: Some(i),
        }) = event
        {
            return *i < self.menu.entries.len() && self.choose(*i, cx);
        }
        match event {
            Event::MouseMove { pos } => {
                let hit = row_at(*pos).filter(|&i| self.selectable(i));
                self.select(hit, cx);
                if let Some(i) = hit {
                    if let MenuEntry::Submenu(m) = &self.menu.entries[i] {
                        self.open_sub(i, m.clone(), cx);
                    }
                }
                self.bounds.contains(*pos)
            }
            Event::MousePress {
                pos,
                button: MouseButton::Left,
            } => match row_at(*pos) {
                Some(i) => self.choose(i, cx),
                None => self.bounds.contains(*pos),
            },
            Event::MouseRelease { pos, .. } | Event::MousePress { pos, .. } => {
                self.bounds.contains(*pos)
            }
            Event::KeyPress {
                key: KeyCode::Char(c),
                modifiers,
            } if !modifiers.ctrl && !modifiers.logo => {
                // An item's access key chooses it.
                let key = c.to_lowercase().next().unwrap_or(*c);
                let row = (0..self.menu.entries.len()).find(|&i| {
                    self.selectable(i) && mnemonic::parse(self.title(i)).key == Some(key)
                });
                if let Some(i) = row {
                    self.select(Some(i), cx);
                    self.choose(i, cx);
                }
                true
            }
            // An open menu takes all typing: an access key's character
            // must not reach the field below.
            Event::Char(_) => true,
            Event::KeyPress { key, .. } => {
                let current = self.current.get();
                match key {
                    KeyCode::Down => self.select(self.step(current, 1), cx),
                    KeyCode::Up => self.select(self.step(current, -1), cx),
                    KeyCode::Home => self.select(self.step(None, 1), cx),
                    KeyCode::End => self.select(self.step(None, -1), cx),
                    KeyCode::Enter | KeyCode::Space => {
                        if let Some(i) = current {
                            self.choose(i, cx);
                        }
                    }
                    KeyCode::Right => match current.map(|i| &self.menu.entries[i]) {
                        Some(MenuEntry::Submenu(m)) => {
                            self.open_sub(current.unwrap_or(0), m.clone(), cx)
                        }
                        _ => {
                            if let Some(switch) = &self.switch {
                                switch(cx, 1);
                            }
                        }
                    },
                    KeyCode::Left if self.depth > 0 => cx.pop_overlay(),
                    KeyCode::Left => {
                        if let Some(switch) = &self.switch {
                            switch(cx, -1);
                        }
                    }
                    KeyCode::Escape => cx.pop_overlay(),
                    _ => return false,
                }
                true
            }
            _ => false,
        }
    }
}
