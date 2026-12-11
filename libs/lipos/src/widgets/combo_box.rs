// SPDX-License-Identifier: MIT OR Apache-2.0
//! ComboBox — a text field that suggests items as the user types; one is
//! picked with the pointer or the keys.

extern crate alloc;
use alloc::{boxed::Box, rc::Rc, string::String, vec::Vec};
use core::cell::{Cell, RefCell};

use crate::dirty::DirtyRegion;
use crate::event::{Event, EventCx, KeyCode};
use crate::layout::{Constraints, Length, Rect, Size};
use crate::node::{IntoNode, Node};
use crate::popup::PopupHandle;
use crate::render_ctx::RenderCtx;
use crate::signal::{Signal, SubscriptionHandle};
use crate::value::Value;
use crate::widgets::{PopupAnchor, TextEdit};

type OnSelect = RefCell<Option<Box<dyn Fn(&str)>>>;

/// What the field, the list and the keys share.
struct Combo {
    selected: Signal<String>,
    text: Signal<String>,
    items: Signal<Vec<String>>,
    /// Indexes into `items` shown in the list.
    matches: Signal<Vec<usize>>,
    highlight: Signal<i32>,
    popup: PopupHandle,
    allow_custom: Cell<bool>,
    on_select: OnSelect,
}

/// `text` folded for matching: composed (NFC), lower case.
fn folded(text: &str) -> String {
    lipos_text::typography::normalized_chars(text)
        .flat_map(char::to_lowercase)
        .collect()
}

impl Combo {
    fn filter(&self, typed: &str) {
        let needle = folded(typed);
        let matches: Vec<usize> = self
            .items
            .get()
            .iter()
            .enumerate()
            .filter(|(_, item)| folded(item).contains(&needle))
            .map(|(i, _)| i)
            .collect();
        let any = !matches.is_empty();
        self.matches.set(matches);
        self.highlight.set(if any { 0 } else { -1 });
        if any && !self.popup.is_open() {
            self.popup.show();
        } else if !any && self.popup.is_open() {
            self.popup.close();
        }
    }

    fn choose(&self, item: String) {
        if *self.selected.get() != item {
            self.selected.set(item.clone());
            if let Some(cb) = &*self.on_select.borrow() {
                cb(&item);
            }
        }
        self.text.set(item);
        self.popup.close();
    }

    /// Enter: the highlighted match, the typed text if custom text is
    /// allowed, else back to the selection.
    fn commit(&self) {
        let h = *self.highlight.get();
        let picked = (self.popup.is_open() && h >= 0)
            .then(|| self.matches.get().get(h as usize).copied())
            .flatten()
            .and_then(|i| self.items.get().get(i).cloned());
        match picked {
            Some(item) => self.choose(item),
            None if self.allow_custom.get() => {
                let typed = self.text.get().clone();
                self.choose(typed);
            }
            None => {
                let back = self.selected.get().clone();
                self.text.set(back);
                self.popup.close();
            }
        }
    }

    fn step(&self, by: i32) {
        if !self.popup.is_open() {
            self.matches.set((0..self.items.get().len()).collect());
            self.highlight.set(-1);
            self.popup.show();
        }
        let n = self.matches.get().len() as i32;
        if n > 0 {
            let h = (*self.highlight.get() + by).rem_euclid(n);
            self.highlight.set(h);
        }
    }
}

/// A field whose typing filters `items` into a list under it (case- and
/// composition-insensitive, so "vi" finds "Việt Nam"). Down / Up open the
/// list and move in it, Enter takes the highlighted item, Escape closes the
/// list; a click on an item takes it. Text typed that is no item is put back
/// on Enter unless [`allow_custom`](Self::allow_custom). `selected` is the
/// chosen text. A [`Dropdown`](super::Dropdown) is the choice without typing.
pub struct ComboBox {
    inner: Box<dyn Node>,
    combo: Rc<Combo>,
    /// Keeps a derived list following its source.
    _items: Value<Vec<String>>,
    width: Length,
}

impl ComboBox {
    /// A combo box choosing among `items`, showing `selected`.
    pub fn new(selected: Signal<String>, items: impl Into<Value<Vec<String>>>) -> Self {
        let items: Value<Vec<String>> = items.into();
        let shown = selected.get().clone();
        let combo = Rc::new(Combo {
            text: Signal::new(shown),
            selected,
            items: Signal::clone(&items),
            matches: Signal::new(Vec::new()),
            highlight: Signal::new(-1),
            popup: PopupHandle::new(),
            allow_custom: Cell::new(false),
            on_select: RefCell::new(None),
        });
        let (edited, submitted, list) = (combo.clone(), combo.clone(), combo.clone());
        let field = TextEdit::new(combo.text.clone())
            .on_edited(move |t| edited.filter(t))
            .on_submitted(move |_| submitted.commit());
        let inner = PopupAnchor::new(field).popup(&combo.popup, move || List {
            combo: list.clone(),
            rows: Vec::new(),
            bounds: Rect::ZERO,
        });
        Self {
            inner: inner.into_node(),
            combo,
            _items: items,
            width: Length::Fixed(200.0),
        }
    }

    /// Let Enter take text that is no item.
    pub fn allow_custom(self) -> Self {
        self.combo.allow_custom.set(true);
        self
    }

    /// Width (default 200 px).
    pub fn width(mut self, width: impl Into<Length>) -> Self {
        self.width = width.into();
        self
    }

    /// Called with each item (or custom text) the user picks.
    pub fn on_selected(self, f: impl Fn(&str) + 'static) -> Self {
        *self.combo.on_select.borrow_mut() = Some(Box::new(f));
        self
    }
}

impl Node for ComboBox {
    fn layout(&mut self, constraints: Constraints, cx: &mut crate::layout::LayoutCx<'_>) -> Size {
        let mut c = constraints;
        c.max.w = self
            .width
            .resolve(constraints.max.w, 200.0)
            .min(constraints.max.w);
        c.min.w = c.max.w;
        self.inner.layout(c, cx)
    }

    fn bounds(&self) -> Rect {
        self.inner.bounds()
    }

    fn paint(&self, cx: &mut RenderCtx<'_>) {
        self.inner.paint(cx);
    }

    fn event(&mut self, event: &Event, cx: &EventCx<'_>) -> bool {
        self.inner.event(event, cx)
    }

    fn unhandled_key(&mut self, event: &Event, _cx: &EventCx<'_>) -> bool {
        match event {
            Event::KeyPress {
                key: KeyCode::Down, ..
            } => self.combo.step(1),
            Event::KeyPress {
                key: KeyCode::Up, ..
            } => self.combo.step(-1),
            Event::KeyPress {
                key: KeyCode::Escape,
                ..
            } if self.combo.popup.is_open() => {
                let back = self.combo.selected.get().clone();
                self.combo.text.set(back);
                self.combo.popup.close();
            }
            _ => return false,
        }
        true
    }

    fn collect_dirty_handles(&mut self, _region: DirtyRegion) -> Vec<SubscriptionHandle> {
        // A selection set from outside shows in the field.
        let combo = self.combo.clone();
        alloc::vec![self.combo.selected.subscribe(move || {
            let s = combo.selected.get().clone();
            if *combo.text.get() != s {
                combo.text.set(s);
            }
        })]
    }

    fn child_count(&self) -> usize {
        1
    }

    fn child(&self, index: usize) -> Option<&dyn Node> {
        (index == 0).then_some(&*self.inner)
    }

    fn child_mut(&mut self, index: usize) -> Option<&mut dyn Node> {
        (index == 0).then_some(&mut *self.inner)
    }
}

#[path = "combo_box_list.rs"]
mod list;
use list::List;

#[cfg(test)]
mod tests {
    use alloc::rc::Rc;
    use alloc::vec;
    use core::cell::RefCell;

    use super::*;
    use crate::testing::Harness;

    fn countries() -> Vec<String> {
        ["Việt Nam", "Nhật Bản", "Pháp"].map(String::from).to_vec()
    }

    fn harness(combo: ComboBox) -> Harness {
        let mut h = Harness::new(
            crate::column![combo, crate::widgets::Space::new(200.0, 150.0)],
            (300, 220),
        );
        h.frame();
        h.click(20.0, 10.0);
        h
    }

    #[test]
    fn typing_filters_without_case_or_composition_and_enter_takes_the_match() {
        let selected = Signal::new(String::from("Pháp"));
        let seen = Rc::new(RefCell::new(vec![]));
        let s = seen.clone();
        let mut h = harness(
            ComboBox::new(selected.clone(), countries())
                .on_selected(move |v| s.borrow_mut().push(String::from(v))),
        );
        h.press(KeyCode::End);
        for _ in 0..4 {
            h.press(KeyCode::Backspace);
        }
        h.type_text("VI");
        h.frame();
        h.type_text("\n");
        assert_eq!(*selected.get(), "Việt Nam");
        assert_eq!(*seen.borrow(), ["Việt Nam"]);
    }

    #[test]
    fn arrows_pick_from_the_whole_list_and_escape_puts_the_text_back() {
        let selected = Signal::new(String::from("Pháp"));
        let mut h = harness(ComboBox::new(selected.clone(), countries()));
        h.press(KeyCode::Down);
        h.frame();
        h.press(KeyCode::Down);
        h.type_text("\n");
        assert_eq!(*selected.get(), "Nhật Bản");
        h.type_text("zz");
        h.frame();
        h.press(KeyCode::Escape);
        h.type_text("\n");
        assert_eq!(*selected.get(), "Nhật Bản", "unknown text is put back");
    }

    #[test]
    fn custom_text_is_taken_only_when_allowed() {
        let selected = Signal::new(String::new());
        let mut h = harness(ComboBox::new(selected.clone(), countries()).allow_custom());
        h.type_text("Lào\n");
        assert_eq!(*selected.get(), "Lào");
    }
}
