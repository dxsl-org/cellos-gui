// SPDX-License-Identifier: MIT OR Apache-2.0
use alloc::format;
use alloc::rc::Rc;
use alloc::vec::Vec;
use core::cell::RefCell;

use super::*;
use crate::event::{Event, KeyCode, MouseButton};
use crate::layout::Point;
use crate::model::VecModel;
use crate::testing::Harness;

#[derive(Clone)]
struct Person {
    name: String,
    age: i32,
}

fn people(n: usize) -> Signal<ModelRc<Person>> {
    let rows: Vec<Person> = (0..n)
        .map(|i| Person {
            name: format!("P{i}"),
            age: i as i32,
        })
        .collect();
    Signal::new(ModelRc::new(VecModel::from(rows)))
}

/// A 300×200 table: header and rows 24 px tall (rows start at y = 24) with
/// 12 px text, columns Name (100 px) and Age (80 px).
fn table(rows: &Signal<ModelRc<Person>>, current: &Signal<i32>) -> TableView<Person> {
    TableView::new(rows)
        .column(TableColumn::new("Name", |p: &Person| p.name.clone()).width(100.0))
        .column(TableColumn::new("Age", |p: &Person| format!("{}", p.age)).width(80.0))
        .current_row(current.clone())
}

#[test]
fn keys_move_the_current_row_and_keep_it_in_view() {
    let (rows, current) = (people(1000), Signal::new(-1));
    let mut h = harness(table(&rows, &current));
    h.click(20.0, 24.0 + 24.0 * 2.0 + 5.0);
    assert_eq!(*current.get(), 2);
    h.press(KeyCode::End);
    assert_eq!(*current.get(), 999);
    let at_end = h.frame();
    h.press(KeyCode::Home);
    assert_eq!(*current.get(), 0);
    assert!(h.frame() != at_end, "scrolled back to the top");
    h.press(KeyCode::Up);
    assert_eq!(*current.get(), 0, "stops at the first row");
    h.press(KeyCode::PageDown);
    assert!(*current.get() > 3);
}

#[test]
fn header_clicks_ask_for_alternating_sorts_and_double_clicks_activate() {
    let (rows, current) = (people(5), Signal::new(-1));
    let sorts = Rc::new(RefCell::new(Vec::new()));
    let opened = Rc::new(RefCell::new(Vec::new()));
    let (s, o) = (sorts.clone(), opened.clone());
    let t = table(&rows, &current)
        .on_sort_requested(move |c, asc| s.borrow_mut().push((c, asc)))
        .on_row_activated(move |r| o.borrow_mut().push(r));
    let mut h = harness(t);
    h.click(130.0, 10.0);
    h.click(130.0, 10.0);
    h.click(30.0, 10.0);
    assert_eq!(*sorts.borrow(), [(1, true), (1, false), (0, true)]);
    h.click(30.0, 24.0 + 30.0);
    h.click(30.0, 24.0 + 30.0);
    h.press(KeyCode::Enter);
    assert_eq!(*opened.borrow(), [1, 1]);
}

#[test]
fn a_dragged_header_edge_resizes_its_column_down_to_24_px() {
    let (rows, current) = (people(5), Signal::new(-1));
    let sorts = Rc::new(RefCell::new(Vec::new()));
    let s = sorts.clone();
    let t = table(&rows, &current).on_sort_requested(move |c, _| s.borrow_mut().push(c));
    let mut h = harness(t);
    let (button, at) = (MouseButton::Left, |x| Point::new(x, 10.0));
    let drag = |h: &mut Harness, from, to| {
        h.send(&[
            Event::MousePress {
                pos: at(from),
                button,
            },
            Event::MouseMove { pos: at(to) },
            Event::MouseRelease {
                pos: at(to),
                button,
            },
        ]);
        h.frame();
    };
    drag(&mut h, 100.0, 160.0);
    h.click(130.0, 10.0);
    drag(&mut h, 160.0, 0.0);
    h.click(50.0, 10.0);
    assert_eq!(
        *sorts.borrow(),
        [0, 1],
        "Name grew to 160, then shrank to 24"
    );
}

#[test]
fn the_current_row_stays_on_its_item_when_rows_come_and_go() {
    let (rows, current) = (people(10), Signal::new(-1));
    let mut h = harness(table(&rows, &current));
    h.click(30.0, 24.0 + 24.0 * 4.0 + 5.0);
    assert_eq!(*current.get(), 4);
    rows.get().insert(
        0,
        Person {
            name: "New".into(),
            age: 0,
        },
    );
    assert_eq!(*current.get(), 5);
    rows.get().remove(1);
    assert_eq!(*current.get(), 4);
    rows.get().remove(4);
    assert_eq!(*current.get(), -1, "its row is gone");
}

fn harness(t: TableView<Person>) -> Harness {
    let mut h = Harness::new(t, (300, 200));
    h.app().set_font_size(12.0);
    h.frame();
    h
}
