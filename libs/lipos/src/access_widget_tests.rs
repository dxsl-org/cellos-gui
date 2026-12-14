// SPDX-License-Identifier: MIT OR Apache-2.0
//! What widgets tell assistive technology and do for it: dialogs, menus,
//! Markdown, message lists, scrolling.

extern crate alloc;
use alloc::{boxed::Box, format, rc::Rc, string::String, vec::Vec};
use core::cell::Cell;

use crate::access::{AccessAction, AccessRole};
use crate::access_tests::{activate, sync, Mirror};
use crate::event::{Event, ScrollUnit};
use crate::layout::Point;
use crate::model::ModelNotify;
use crate::node::Node;
use crate::prelude::*;
use crate::testing::Harness;
use crate::widgets::{Dialog, FlexBox, FlexItem, KeyedProvider, Markdown, MessageList, ScrollArea};

#[test]
fn dialog_buttons_are_parts_a_click_runs() {
    let chosen = Rc::new(Cell::new(0));
    let c = chosen.clone();
    let mut h = Harness::new(Text::new("behind"), (400, 300));
    h.app().push_modal(
        Dialog::new("Delete chat?")
            .button("Cancel", || {})
            .button("Delete", move || c.set(c.get() + 1)),
    );
    let mut m = activate(&mut h);
    let dialog = m.find(AccessRole::Dialog, "Delete chat?");
    assert!(m.nodes[&dialog].node.modal);
    let delete = m.find(AccessRole::Button, "Delete");
    assert!(m.nodes[&dialog].children.contains(&delete));
    assert!(h.app().access_action(delete, AccessAction::Click));
    assert_eq!(chosen.get(), 1);
    sync(&mut h, &mut m);
    assert!(!m.reachable().contains(&dialog), "the dialog closed");
}

/// `n` rows of text, keyed by their number.
struct Messages(u64, ModelNotify);

impl KeyedProvider for Messages {
    fn len(&self) -> usize {
        self.0 as usize
    }
    fn key(&self, i: usize) -> u64 {
        i as u64
    }
    fn build(&self, i: usize) -> Box<dyn Node> {
        Box::new(Text::new(format!("Message {i}")))
    }
    fn estimate(&self, _i: usize) -> f32 {
        20.0
    }
    fn notify(&self) -> Option<&ModelNotify> {
        Some(&self.1)
    }
}

fn wheel(h: &mut Harness, lines: f32) {
    h.send(&[Event::Scroll {
        pos: Point::new(50.0, 100.0),
        delta_x: 0.0,
        delta_y: lines,
        unit: ScrollUnit::Lines,
    }]);
    for _ in 0..20 {
        h.advance(16);
    }
}

#[test]
fn message_row_id_stable_across_scroll() {
    let list = MessageList::new(Messages(1000, ModelNotify::new(1000)));
    let mut h = Harness::new(list, (200, 200));
    let mut m = activate(&mut h);
    let last = m.find(AccessRole::ListItem, "Message 999");
    let list = m.find(AccessRole::List, "");
    wheel(&mut h, 300.0);
    sync(&mut h, &mut m);
    let shown = &m.nodes[&list].children;
    assert!(!shown.contains(&last), "scrolled far up");
    let up = m.find(
        AccessRole::ListItem,
        &format!("Message {}", m.label_of(shown[shown.len() / 2])),
    );
    wheel(&mut h, -10_000.0);
    sync(&mut h, &mut m);
    assert_eq!(m.find(AccessRole::ListItem, "Message 999"), last);
    wheel(&mut h, 300.0);
    sync(&mut h, &mut m);
    assert!(m.nodes[&list].children.contains(&up), "same row, same id");
}

impl Mirror {
    /// The number in "Message n" of node `id`.
    fn label_of(&self, id: u64) -> u64 {
        self.nodes[&id].node.label["Message ".len()..]
            .parse()
            .unwrap()
    }
}

#[test]
fn scroll_into_view_scrolls_the_area() {
    let rows: Vec<Box<dyn Node>> = (0..40)
        .map(|i| Box::new(Button::new(format!("Row {i}"))) as Box<dyn Node>)
        .collect();
    let mut h = Harness::new(
        ScrollArea::new(FlexBox::column().with_children(rows)),
        (200, 200),
    );
    let mut m = activate(&mut h);
    let row = m.find(AccessRole::Button, "Row 30");
    assert!(m.nodes[&row].node.bounds.y > 200.0);
    assert!(h.app().access_action(row, AccessAction::ScrollIntoView));
    sync(&mut h, &mut m);
    let b = m.nodes[&row].node.bounds;
    assert!(b.y >= 0.0 && b.y + b.h <= 200.0, "{b:?} shows");
}

#[test]
fn menu_items_are_parts_a_click_runs() {
    use crate::widgets::{Menu, MenuBar, MenuItem};
    let saved = Rc::new(Cell::new(0));
    let s = saved.clone();
    let bar = MenuBar::new([Menu::new("&File")
        .item(
            MenuItem::new("&Save")
                .shortcut("Ctrl+S")
                .on_activated(move || s.set(s.get() + 1)),
        )
        .item(MenuItem::new("&Quit").enabled(false))]);
    let mut h = Harness::new(crate::column![bar, Text::new("body")], (240, 160));
    h.frame();
    h.click(15.0, 10.0);
    let mut m = activate(&mut h);
    let menu = m.find(AccessRole::Menu, "File");
    let save = m.find(AccessRole::MenuItem, "Save");
    let quit = m.find(AccessRole::MenuItem, "Quit");
    assert_eq!(m.nodes[&menu].children, [save, quit]);
    assert_eq!(m.nodes[&save].node.description, "Ctrl+S");
    assert!(m.nodes[&quit].node.disabled);
    assert!(h.app().access_action(save, AccessAction::Click));
    assert_eq!(saved.get(), 1);
    sync(&mut h, &mut m);
    assert!(!m.reachable().contains(&menu), "the menu closed");
}

#[test]
fn markdown_blocks_are_parts() {
    let mut h = Harness::new(
        Markdown::new("# Title\n\nHello **world**\n\n- [x] done\n\n```\nlet x;\n```"),
        (300, 300),
    );
    let m = activate(&mut h);
    let doc = m.nodes[&m.root].children[0];
    let parts: Vec<_> = m.nodes[&doc]
        .children
        .iter()
        .map(|id| {
            let n = &m.nodes[id].node;
            (n.role.unwrap(), n.label.as_str(), n.level, n.checked)
        })
        .collect();
    assert_eq!(
        parts,
        [
            (AccessRole::Heading, "Title", 1, None),
            (AccessRole::Paragraph, "Hello world", 0, None),
            (AccessRole::ListItem, "done", 0, Some(true)),
            (AccessRole::Code, "let x;", 0, None),
        ]
    );
}

#[test]
fn message_rows_read_top_to_bottom_after_scrolling() {
    let list = MessageList::new(Messages(1000, ModelNotify::new(1000)));
    let mut h = Harness::new(list, (200, 200));
    let mut m = activate(&mut h);
    let list = m.find(AccessRole::List, "");
    for lines in [-40.0, 25.0, -60.0, 10.0] {
        wheel(&mut h, lines);
        sync(&mut h, &mut m);
        let shown: Vec<u64> = m.nodes[&list]
            .children
            .iter()
            .map(|id| m.label_of(*id))
            .collect();
        assert!(shown.windows(2).all(|w| w[0] + 1 == w[1]), "{shown:?}");
    }
}

#[test]
fn scroll_into_view_shows_a_markdown_block() {
    let mut text = String::new();
    for i in 0..60 {
        text.push_str(&format!("Paragraph {i}.\n\n"));
    }
    let mut h = Harness::new(ScrollArea::new(Markdown::new(text)), (300, 200));
    let mut m = activate(&mut h);
    let block = m.find(AccessRole::Paragraph, "Paragraph 50.");
    assert!(h.app().access_action(block, AccessAction::ScrollIntoView));
    sync(&mut h, &mut m);
    let b = m.nodes[&block].node.bounds;
    assert!(b.y >= 0.0 && b.y + b.h <= 200.0, "{b:?} shows");
}

#[test]
fn scroll_into_view_scrolls_nested_areas() {
    let rows: Vec<Box<dyn Node>> = (0..30)
        .map(|i| Box::new(Button::new(format!("Row {i}"))) as Box<dyn Node>)
        .collect();
    let inner = FlexBox::column().height(120.0).item(FlexItem::grow(
        ScrollArea::new(FlexBox::column().with_children(rows)),
        1.0,
    ));
    let page = FlexBox::column()
        .child(crate::widgets::Space::new(10.0, 400.0))
        .child(inner);
    let mut h = Harness::new(ScrollArea::new(page), (200, 200));
    let mut m = activate(&mut h);
    let row = m.find(AccessRole::Button, "Row 25");
    assert!(h.app().access_action(row, AccessAction::ScrollIntoView));
    sync(&mut h, &mut m);
    let b = m.nodes[&row].node.bounds;
    assert!(
        b.y >= 0.0 && b.y + b.h <= 200.0,
        "{b:?} shows in the window"
    );
}
