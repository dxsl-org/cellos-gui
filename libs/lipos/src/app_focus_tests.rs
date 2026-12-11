// SPDX-License-Identifier: MIT OR Apache-2.0
extern crate alloc;
use alloc::{boxed::Box, rc::Rc, string::String};
use core::cell::Cell;

use super::super::App;
use crate::event::{Event, KeyCode, Modifiers, MouseButton};
use crate::layout::{Point, Rect};
use crate::renderer::TargetRenderer;
use crate::signal::Signal;
use crate::target::BufferTarget;
use crate::widgets::{Button, Card, ScrollArea, TextEdit};
use crate::IntoNode;

fn app(root: impl IntoNode) -> App {
    let mut app = App::new(
        root.into_node(),
        Box::new(TargetRenderer::new(BufferTarget::new(400, 300))),
    );
    app.tick(&[]);
    app
}

/// Click the `i`th focusable node (tab order).
fn click_nth(app: &mut App, i: usize) {
    let at = app.focus.list[i].1;
    click(app, at);
}

fn click(app: &mut App, at: Rect) {
    let pos = Point::new(at.x + 2.0, at.y + at.h / 2.0);
    let button = MouseButton::Left;
    app.tick(&[
        Event::MousePress { pos, button },
        Event::MouseRelease { pos, button },
    ]);
}

fn key(app: &mut App, key: KeyCode, shift: bool) {
    let modifiers = Modifiers {
        shift,
        ..Modifiers::default()
    };
    app.tick(&[
        Event::KeyPress { key, modifiers },
        Event::KeyRelease { key },
    ]);
}

fn counter() -> (Rc<Cell<u32>>, impl Fn() + 'static) {
    let n = Rc::new(Cell::new(0));
    let m = n.clone();
    (n, move || m.set(m.get() + 1))
}

#[test]
fn typing_reaches_only_the_field_that_was_clicked_last() {
    let (a, b) = (Signal::new(String::new()), Signal::new(String::new()));
    let mut app = app(crate::column![
        TextEdit::new(a.clone()),
        TextEdit::new(b.clone())
    ]);
    click_nth(&mut app, 0);
    app.tick(&[Event::Char('1')]);
    click_nth(&mut app, 1);
    app.tick(&[Event::Char('2')]);
    key(&mut app, KeyCode::Tab, true); // back to the first field
    app.tick(&[Event::Char('3')]);
    assert_eq!((a.get().as_str(), b.get().as_str()), ("13", "2"));
}

#[test]
fn keys_reach_no_field_while_nothing_is_focused() {
    let text = Signal::new(String::new());
    let mut app = app(crate::column![TextEdit::new(text.clone())]);
    app.tick(&[Event::Char('x')]);
    click(&mut app, Rect::new(390.0, 290.0, 4.0, 4.0)); // empty space
    app.tick(&[Event::Char('y')]);
    assert_eq!(&*text.get(), "");
}

#[test]
fn tab_and_enter_reach_buttons_inside_cards_and_scroll_areas() {
    let (in_card, on_card) = counter();
    let (in_scroll, on_scroll) = counter();
    let mut app = app(crate::column![
        Card::new(Button::new("A").on_clicked(on_card)),
        ScrollArea::new(crate::column![Button::new("B").on_clicked(on_scroll)])
    ]);
    key(&mut app, KeyCode::Tab, false);
    key(&mut app, KeyCode::Enter, false);
    key(&mut app, KeyCode::Tab, false);
    key(&mut app, KeyCode::Enter, false);
    assert_eq!((in_card.get(), in_scroll.get()), (1, 1));
}

#[test]
fn enter_in_a_field_submits_it() {
    let submitted = Rc::new(core::cell::RefCell::new(String::new()));
    let sink = submitted.clone();
    let mut app = app(crate::column![TextEdit::new(Signal::new(String::from(
        "hi"
    )))
    .on_submitted(move |s| sink.borrow_mut().push_str(s))]);
    key(&mut app, KeyCode::Tab, false);
    key(&mut app, KeyCode::Enter, false);
    assert_eq!(&*submitted.borrow(), "hi");
}

#[test]
fn a_modal_traps_focus_and_escape_restores_the_field_behind_it() {
    let (behind, inside) = (Signal::new(String::new()), Signal::new(String::new()));
    let mut app = app(crate::column![TextEdit::new(behind.clone())]);
    click_nth(&mut app, 0);
    app.push_modal(crate::column![TextEdit::new(inside.clone())]);
    app.tick(&[]);
    app.tick(&[Event::Char('x')]); // nothing in the modal is focused yet
    key(&mut app, KeyCode::Tab, false);
    key(&mut app, KeyCode::Tab, false); // wraps inside the modal
    app.tick(&[Event::Char('m')]);
    key(&mut app, KeyCode::Escape, false);
    app.tick(&[]);
    app.tick(&[Event::Char('r')]);
    assert_eq!((behind.get().as_str(), inside.get().as_str()), ("r", "m"));
}

#[test]
fn tab_and_enter_reach_rows_of_a_virtual_list() {
    use crate::widgets::list_view::{VecProvider, VirtualListView};
    let (clicked, on_click) = counter();
    let on_click = Rc::new(on_click);
    let rows = Signal::new(alloc::vec![0u8, 1]);
    let list = VirtualListView::new(VecProvider::new(rows, 30.0, move |_, _| {
        let on_click = on_click.clone();
        Box::new(Button::new("row").on_clicked(move || on_click()))
    }));
    let mut app = app(list);
    key(&mut app, KeyCode::Tab, false);
    key(&mut app, KeyCode::Tab, false);
    key(&mut app, KeyCode::Enter, false);
    assert_eq!(clicked.get(), 1);
    assert_eq!(app.focus.list.len(), 2, "one stop per bound row");
}
