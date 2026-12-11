// SPDX-License-Identifier: MIT OR Apache-2.0
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;
use core::cell::RefCell;

use crate::event::{Event, KeyCode, Modifiers, MouseButton};
use crate::layout::Point;
use crate::prelude::*;
use crate::testing::Harness;

type Log = Rc<RefCell<Vec<&'static str>>>;

fn item(title: &'static str, log: &Log) -> MenuItem {
    let log = log.clone();
    MenuItem::new(title).on_activated(move || log.borrow_mut().push(title))
}

/// Copy, (separator), a disabled Paste, a Case submenu with Upper.
fn edit_menu(log: &Log) -> Menu {
    Menu::new("Edit")
        .item(item("Copy", log).shortcut("Ctrl+C"))
        .separator()
        .item(item("Paste", log).enabled(false))
        .submenu(Menu::new("Case").item(item("Upper", log)))
}

fn right_click(h: &mut Harness, x: f32, y: f32) {
    let (pos, button) = (Point::new(x, y), MouseButton::Right);
    h.send(&[
        Event::MousePress { pos, button },
        Event::MouseRelease { pos, button },
    ]);
    h.frame();
}

fn area(log: &Log) -> Harness {
    let root = ContextMenuArea::new(Space::new(300.0, 200.0), edit_menu(log));
    let mut h = Harness::new(root, (400, 300));
    h.frame();
    h
}

#[test]
fn keys_skip_separators_and_disabled_items_and_enter_runs_one() {
    let log = Log::default();
    let mut h = area(&log);
    right_click(&mut h, 20.0, 20.0);
    h.press(KeyCode::Down); // Copy
    h.press(KeyCode::Down); // skips the separator and Paste: Case
    h.press(KeyCode::Down); // wraps to Copy
    h.press(KeyCode::Enter);
    h.frame();
    assert_eq!(*log.borrow(), ["Copy"]);
    h.press(KeyCode::Enter);
    assert_eq!(log.borrow().len(), 1, "the menu closed after the choice");
}

#[test]
fn right_opens_a_submenu_left_closes_it_escape_closes_the_menu() {
    let log = Log::default();
    let mut h = area(&log);
    right_click(&mut h, 20.0, 20.0);
    h.press(KeyCode::End); // Case
    h.press(KeyCode::Right);
    h.frame();
    h.press(KeyCode::Down);
    h.press(KeyCode::Left);
    h.frame();
    h.press(KeyCode::Right);
    h.frame();
    h.press(KeyCode::Down);
    h.press(KeyCode::Enter);
    h.frame();
    assert_eq!(*log.borrow(), ["Upper"], "one choice closes every level");
    right_click(&mut h, 20.0, 20.0);
    h.press(KeyCode::Escape);
    h.frame();
    h.press(KeyCode::Down);
    h.press(KeyCode::Enter);
    assert_eq!(log.borrow().len(), 1, "Escape closed it");
}

#[test]
fn a_click_on_an_item_runs_it_and_a_press_outside_closes_the_menu() {
    let log = Log::default();
    let mut h = area(&log);
    right_click(&mut h, 20.0, 20.0);
    h.click(40.0, 20.0 + 4.0 + 10.0); // first row: Copy
    h.frame();
    assert_eq!(*log.borrow(), ["Copy"]);
    right_click(&mut h, 20.0, 20.0);
    h.click(390.0, 290.0);
    h.frame();
    h.click(40.0, 34.0);
    assert_eq!(log.borrow().len(), 1, "closed by the press outside");
}

#[test]
fn shift_f10_opens_the_menu_from_a_focused_widget_inside() {
    let log = Log::default();
    let field = TextEdit::new(Signal::new(String::new()));
    let root = ContextMenuArea::new(crate::column![field], edit_menu(&log));
    let mut h = Harness::new(root, (400, 300));
    h.frame();
    h.click(20.0, 10.0);
    let shift = Modifiers {
        shift: true,
        ..Modifiers::default()
    };
    h.press_with(KeyCode::F(10), shift);
    h.frame();
    h.press(KeyCode::Down);
    h.press(KeyCode::Enter);
    assert_eq!(*log.borrow(), ["Copy"]);
}

#[test]
fn a_menu_bar_opens_by_click_and_keys_and_moves_between_menus() {
    let log = Log::default();
    let file = Menu::new("File").item(item("Quit", &log));
    let bar = MenuBar::new([file, edit_menu(&log)]);
    let mut h = Harness::new(
        crate::column![bar, Space::new(300.0, 200.0)].gap(0.0),
        (400, 300),
    );
    h.frame();
    h.click(20.0, 10.0); // File
    h.frame();
    h.press(KeyCode::Right); // to Edit
    h.frame();
    h.press(KeyCode::Down);
    h.press(KeyCode::Enter);
    h.frame();
    assert_eq!(*log.borrow(), ["Copy"]);
    h.click(20.0, 10.0);
    h.frame();
    h.click(20.0, 10.0);
    h.frame();
    h.press(KeyCode::Down);
    h.press(KeyCode::Enter);
    assert_eq!(
        log.borrow().len(),
        1,
        "a second click on the open title closed it"
    );
}

#[test]
fn a_tooltip_shows_after_the_pointer_rests_and_hides_when_it_leaves() {
    let root = crate::column![
        Tooltip::new(Text::new("Save"), "Ctrl+S"),
        Space::new(200.0, 100.0)
    ];
    let mut h = Harness::new(root, (300, 200));
    let plain = h.frame();
    h.send(&[Event::MouseMove {
        pos: Point::new(10.0, 8.0),
    }]);
    assert_eq!(
        h.app().next_deadline(),
        Some(super::super::tooltip::DELAY_MS)
    );
    h.advance(300);
    assert!(h.frame() == plain, "not yet");
    h.advance(200);
    let shown = h.frame();
    assert!(shown != plain, "the hint shows after half a second");
    h.send(&[Event::MouseMove {
        pos: Point::new(150.0, 150.0),
    }]);
    assert!(h.frame() == plain, "leaving hides it");
}
