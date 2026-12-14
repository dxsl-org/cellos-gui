// SPDX-License-Identifier: MIT OR Apache-2.0
//! Menus: what a [`ContextMenuArea`] or a [`MenuBar`] shows — items with
//! shortcuts, check marks and submenus, separated into groups.

extern crate alloc;
use crate::widgets::mnemonic;
use alloc::{rc::Rc, string::String, vec::Vec};

use crate::value::Value;

#[path = "menu_bar.rs"]
mod bar;
#[path = "menu_context.rs"]
mod context;
#[path = "menu_popup.rs"]
mod popup;

pub use bar::MenuBar;
pub use context::ContextMenuArea;

/// A list of entries under a title (the title shows in a [`MenuBar`] and on
/// a submenu's row).
///
/// ```
/// use lipos::prelude::*;
///
/// let edit = Menu::new("Edit")
///     .item(MenuItem::new("Copy").shortcut("Ctrl+C").on_activated(|| {}))
///     .separator()
///     .submenu(Menu::new("Case").item(MenuItem::new("UPPER")).item(MenuItem::new("lower")));
/// let area = ContextMenuArea::new(Text::new("Right-click me"), edit);
/// # let _ = area;
/// ```
#[derive(Clone)]
pub struct Menu {
    pub(crate) title: String,
    pub(crate) entries: Vec<MenuEntry>,
}

/// One row of a [`Menu`].
#[derive(Clone)]
pub(crate) enum MenuEntry {
    Item(MenuItem),
    Separator,
    Submenu(Rc<Menu>),
}

impl Menu {
    /// An empty menu titled `title`.
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            entries: Vec::new(),
        }
    }

    /// Add `item`.
    pub fn item(mut self, item: MenuItem) -> Self {
        self.entries.push(MenuEntry::Item(item));
        self
    }

    /// Add a line between groups of entries.
    pub fn separator(mut self) -> Self {
        self.entries.push(MenuEntry::Separator);
        self
    }

    /// Add `menu` as a submenu, opened from a row with its title.
    pub fn submenu(mut self, menu: Menu) -> Self {
        self.entries.push(MenuEntry::Submenu(Rc::new(menu)));
        self
    }
}

/// An entry of a [`Menu`]: a title, an optional shortcut shown on the right,
/// an optional check mark, and what it does. A `&` in the title marks its
/// access key (`&Open`: O, underlined; `&&` is a literal `&`): typing it in
/// the open menu chooses the item.
#[derive(Clone)]
pub struct MenuItem {
    pub(crate) title: String,
    pub(crate) shortcut: String,
    pub(crate) enabled: Rc<Value<bool>>,
    pub(crate) checked: Option<Rc<Value<bool>>>,
    pub(crate) on_activate: Option<Rc<dyn Fn()>>,
}

impl MenuItem {
    /// An enabled item titled `title` that does nothing yet.
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            shortcut: String::new(),
            enabled: Rc::new(Value::constant(true)),
            checked: None,
            on_activate: None,
        }
    }

    /// Show `keys` on the right (`Ctrl+S`, see
    /// [`KeyCombo::parse`](crate::shortcuts::KeyCombo::parse)). In a
    /// [`MenuBar`] the keys also run the item while the bar is in the tree,
    /// menu closed; elsewhere bind them yourself.
    pub fn shortcut(mut self, keys: impl Into<String>) -> Self {
        self.shortcut = keys.into();
        self
    }

    /// Whether the item can be chosen (default: yes); a disabled item is
    /// greyed and skipped by the arrow keys.
    pub fn enabled(mut self, enabled: impl Into<Value<bool>>) -> Self {
        self.enabled = Rc::new(enabled.into());
        self
    }

    /// Show a check mark while `checked` holds.
    pub fn checked(mut self, checked: impl Into<Value<bool>>) -> Self {
        self.checked = Some(Rc::new(checked.into()));
        self
    }

    /// Run `f` when the item is chosen; the menu then closes.
    pub fn on_activated(mut self, f: impl Fn() + 'static) -> Self {
        self.on_activate = Some(Rc::new(f));
        self
    }
}

#[cfg(test)]
#[path = "menu_tests.rs"]
mod tests;

/// How a menu entry reads: its title without the access-key marker, its
/// shortcut as the description; bounds and selection are the popup's.
pub(crate) fn describe(entry: &MenuEntry) -> crate::access::AccessNode {
    use crate::access::{AccessNode, AccessRole};
    match entry {
        MenuEntry::Item(item) => {
            let mut node = AccessNode::new(AccessRole::MenuItem, mnemonic::parse(&item.title).text);
            node.description.clone_from(&item.shortcut);
            node.disabled = !*item.enabled.get();
            node.checked = item.checked.as_ref().map(|c| *c.get());
            node.clickable = !node.disabled;
            node
        }
        MenuEntry::Submenu(menu) => {
            let mut node = AccessNode::new(AccessRole::MenuItem, mnemonic::parse(&menu.title).text);
            node.clickable = true;
            node
        }
        MenuEntry::Separator => AccessNode::new(AccessRole::Separator, ""),
    }
}
