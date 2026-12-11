// SPDX-License-Identifier: MIT OR Apache-2.0
//! `todo.lipos` written by hand with the Rust API: list properties are
//! `Signal<ModelRc<T>>`, rows come from `FlexBox::repeat` and
//! `ListView::rows`, and handlers edit the models.

use std::rc::Rc;

use lipos::prelude::widget::*;

use super::{assert_twins, sweep};
use crate::todo::{self, Task};

pub(crate) struct Lists {
    pub tasks: Signal<ModelRc<Task>>,
    pub log: Signal<ModelRc<String>>,
}

fn task(title: &str, done: bool) -> Task {
    Task {
        title: title.into(),
        done,
    }
}

/// One task: its number, a checkbox writing `done` back, `!` appending to the
/// title, `x` removing it.
fn task_row(lists: &Lists, t: Signal<Task>, i: Signal<i32>) -> impl IntoNode {
    let (tasks, log) = (lists.tasks.clone(), lists.log.clone());
    let toggle = {
        let (tasks, t, i) = (tasks.clone(), t.clone(), i.clone());
        move |on| {
            let mut row = t.value();
            row.done = on;
            tasks.value().set(i.value() as usize, row);
        }
    };
    let shout = {
        let (tasks, i) = (tasks.clone(), i.clone());
        move || {
            let at = i.value() as usize;
            let mut row = tasks.value().row(at);
            row.title.push('!');
            log.value().push(row.title.clone());
            tasks.value().set(at, row);
        }
    };
    let remove = {
        let i = i.clone();
        move || tasks.value().remove(i.value() as usize)
    };
    lipos::row![
        Text::new(i.map(|i| format!("{}.", i + 1))),
        Checkbox::new(t.map(|t| t.done))
            .label(t.map(|t| t.title.clone()))
            .on_toggled(toggle),
        Button::new("!").on_clicked(shout),
        Button::new("x").on_clicked(remove),
    ]
}

pub(crate) fn app() -> (impl IntoNode, Lists) {
    let lists = Lists {
        tasks: Signal::new(ModelRc::from(vec![
            task("write spec", true),
            task("ship", false),
        ])),
        log: Signal::new(ModelRc::default()),
    };
    let draft = Signal::new(String::from("new task"));
    let add: Rc<dyn Fn()> = Rc::new({
        let (tasks, log, draft) = (lists.tasks.clone(), lists.log.clone(), draft.clone());
        move || {
            tasks.value().push(task(&draft.value(), false));
            log.value().push(format!("added {}", draft.value()));
        }
    });
    let clear = {
        let (tasks, log) = (lists.tasks.clone(), lists.log.clone());
        move || {
            tasks.value().clear();
            log.value().clear();
        }
    };
    let count = ModelRc::length_of(&lists.tasks);
    let rows = {
        let handles = Lists {
            tasks: lists.tasks.clone(),
            log: lists.log.clone(),
        };
        move |t, i| task_row(&handles, t, i)
    };
    let root = lipos::column![]
        .child(Text::new(count.map(|n| format!("{n} tasks"))))
        .repeat(&lists.tasks, rows)
        .child(lipos::row![
            TextEdit::new(&draft).width(100.0),
            Button::new("Add").on_clicked(move || add()),
            Button::new("Clear").on_clicked(clear),
        ])
        .child(Text::new("0: a"))
        .child(Text::new("1: b"))
        .child(When::new(
            count.map(|n| *n == 0),
            lipos::column![].repeat(&lists.log, |line, _| {
                Text::new(line.map(|l| format!("log: {l}")))
            }),
        ))
        .child(
            ListView::rows(&lists.log, |line, _| Text::new(&line))
                .item_height(16.0)
                .height(48.0),
        );
    (root, lists)
}

/// The rows of every list, for comparing state.
fn rows<T: Clone + 'static>(m: ModelRc<T>) -> Vec<T> {
    (0..m.len()).filter_map(|i| m.get(i)).collect()
}

fn state(lists: &Lists) -> (Vec<Task>, Vec<String>) {
    (rows(lists.tasks.value()), rows(lists.log.value()))
}

#[test]
fn todo_matches_its_rust_twin() {
    let ejected = todo::App::new();
    let e = Lists {
        tasks: ejected.tasks.clone(),
        log: ejected.log.clone(),
    };
    let (twin, t) = app();
    assert_twins(
        (320, 240),
        (ejected.into_node(), || state(&e)),
        (twin.into_node(), || state(&t)),
        &sweep(320.0, 240.0),
    );
    // The sweep edited the lists: rows were added, renamed or removed.
    assert_ne!(
        state(&t).0,
        vec![task("write spec", true), task("ship", false)]
    );
}
