// SPDX-License-Identifier: MIT OR Apache-2.0
//! Repeated rows follow their model without rebuilding untouched rows.

extern crate alloc;
use alloc::{format, rc::Rc, string::String, vec::Vec};
use core::cell::Cell;

use crate::model::ModelRc;
use crate::prelude::*;
use crate::testing::Harness;

/// A column of the model's rows, counting how many rows were built.
fn column(models: &Signal<ModelRc<String>>, built: &Rc<Cell<usize>>) -> FlexBox {
    let built = Rc::clone(built);
    FlexBox::column()
        .hug()
        .child(Text::new("head"))
        .repeat(models, move |name, i| {
            built.set(built.get() + 1);
            Text::new(name.zip(&i).map(|(n, i)| format!("{i}: {n}")))
        })
        .child(Text::new("tail"))
}

fn strings(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| String::from(*s)).collect()
}

#[test]
fn edits_build_only_the_rows_they_add() {
    let models = Signal::new(ModelRc::from(strings(&["a", "b"])));
    let built = Rc::new(Cell::new(0));
    let mut ui = Harness::new(column(&models, &built), (200, 200));
    assert_eq!(built.get(), 2);

    let model = models.get().clone();
    model.push(String::from("c"));
    ui.frame();
    assert_eq!(built.get(), 3, "one new row");
    model.set(0, String::from("A"));
    ui.frame();
    assert_eq!(built.get(), 3, "a changed row is updated, not rebuilt");
    model.remove(0);
    ui.frame();
    assert_eq!(built.get(), 3, "a removed row builds nothing");

    let expected = column(&Signal::new(ModelRc::from(strings(&["b", "c"]))), &built);
    assert!(
        ui.frame() == crate::testing::render(expected, (200, 200)),
        "rows and indices follow"
    );
}

#[test]
fn a_changed_row_repaints_only_itself() {
    // Progress bars: a new value never changes their size, so no layout runs.
    let models = Signal::new(ModelRc::from(alloc::vec![0.1f32, 0.2, 0.3]));
    let root = FlexBox::column()
        .hug()
        .child(Text::new("head"))
        .repeat(&models, |value, _| ProgressBar::new(&value));
    let mut ui = Harness::new(root, (200, 200));
    ui.frame();
    ui.take_damage();
    models.get().set(2, 0.9);
    ui.frame();
    let damage = ui.take_damage().expect("the row repaints");
    assert!(damage.h < 40, "only one row's height: {damage:?}");
    assert!(damage.y > 20, "not the head or first rows: {damage:?}");
}

#[test]
fn a_replaced_model_rebuilds_the_rows() {
    let models = Signal::new(ModelRc::from(strings(&["a"])));
    let built = Rc::new(Cell::new(0));
    let mut ui = Harness::new(column(&models, &built), (200, 200));
    models.set(ModelRc::from(strings(&["x", "y"])));
    let frame = ui.frame();
    assert_eq!(built.get(), 3);
    let expected = column(&Signal::new(ModelRc::from(strings(&["x", "y"]))), &built);
    assert!(frame == crate::testing::render(expected, (200, 200)));
}

#[test]
fn a_virtual_list_builds_only_rows_in_view() {
    let rows: Vec<String> = (0..10_000).map(|i| format!("row {i}")).collect();
    let models = Signal::new(ModelRc::from(rows));
    let built = Rc::new(Cell::new(0));
    let counter = Rc::clone(&built);
    let list = ListView::rows(&models, move |name, _| {
        counter.set(counter.get() + 1);
        Text::new(&name)
    })
    .item_height(20.0)
    .height(200.0);
    let mut ui = Harness::new(list, (200, 300));
    ui.frame();
    assert!(
        built.get() <= 13,
        "built {} rows for a 10-row viewport",
        built.get()
    );
    models.get().set(3, String::from("changed"));
    ui.frame();
    assert!(built.get() <= 13, "a changed row is updated in place");
}

#[test]
fn removing_the_focused_row_drops_focus() {
    let models = Signal::new(ModelRc::from(alloc::vec![1, 2]));
    let edits: Rc<core::cell::RefCell<Vec<Signal<String>>>> = Rc::default();
    let made = Rc::clone(&edits);
    let root = FlexBox::column().hug().repeat(&models, move |_, _| {
        let text = Signal::new(String::new());
        made.borrow_mut().push(text.clone());
        TextEdit::new(&text)
    });
    let mut ui = Harness::new(root, (200, 200));
    ui.click(10.0, 10.0);
    ui.type_text("a");
    assert_eq!(&*edits.borrow()[0].get(), "a", "the first row has focus");
    models.get().remove(0);
    ui.frame();
    ui.type_text("x");
    for text in edits.borrow().iter() {
        assert!(
            !text.get().contains('x'),
            "typing reached a row after its focus was removed"
        );
    }
}
