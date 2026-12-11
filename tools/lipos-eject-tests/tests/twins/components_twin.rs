// SPDX-License-Identifier: MIT OR Apache-2.0
//! `components.lipos` written by hand with the Rust API: component structs are
//! `Clone` handles (signals, a `Callback`, an action, a `TreeSlot`).

use std::rc::Rc;

use lipos::prelude::widget::*;

#[derive(Clone)]
pub(crate) struct Search {
    pub status: Signal<String>,
    submitted: Callback<(String,), bool>,
    cleared: Callback<()>,
    clear: Rc<dyn Fn()>,
    tree: TreeSlot,
}

impl Search {
    pub(crate) fn new() -> Self {
        let status = Signal::new(String::new());
        let submitted = Callback::<(String,), bool>::new();
        let cleared = Callback::<()>::new();
        let query = Signal::new(String::new());
        let clear: Rc<dyn Fn()> = Rc::new({
            let (query, status, cleared) = (query.clone(), status.clone(), cleared.clone());
            move || {
                query.set(String::new());
                status.set(String::new());
                cleared.call(());
            }
        });
        let go = {
            let (status, submitted, query) = (status.clone(), submitted.clone(), query.clone());
            move || {
                let text = query.get().clone();
                let found = submitted.call((text,));
                status.set(String::from(if found { "found" } else { "no match" }));
            }
        };
        let on_clear = {
            let clear = clear.clone();
            move || clear()
        };
        let shown = query.zip(&status).map(|(text, status)| {
            if text.is_empty() {
                String::from("type something")
            } else {
                status.clone()
            }
        });
        let tree = lipos::row![
            TextEdit::new(&query).placeholder("Search").width(120.0),
            Button::new("Go").on_clicked(go),
            Button::new("Clear").on_clicked(on_clear),
            Text::new(shown),
        ];
        Self {
            status,
            submitted,
            cleared,
            clear,
            tree: TreeSlot::new(tree),
        }
    }

    pub(crate) fn on_submitted(&self, f: impl Fn(String) -> bool + 'static) {
        self.submitted.set(move |(query,)| f(query));
    }

    pub(crate) fn on_cleared(&self, f: impl Fn() + 'static) {
        self.cleared.set(move |()| f());
    }

    pub(crate) fn clear(&self) {
        (self.clear)()
    }
}

impl IntoNode for Search {
    fn into_node(self) -> Box<dyn Node> {
        self.tree.into_node()
    }
}

/// The app's public properties (searches, level), and the status of its
/// first `Search`.
pub(crate) type State = (Signal<i32>, Signal<f32>, Signal<String>);

pub(crate) fn app() -> (impl IntoNode, State) {
    let searches = Signal::new(0);
    let level = Signal::new(0.25f32);
    let note = Signal::new(String::from("note"));

    let search = Search::new();
    search.on_submitted({
        let searches = searches.clone();
        move |query| {
            searches.update(|n| *n += 1);
            query == "lipos"
        }
    });
    search.on_cleared({
        let note = note.clone();
        move || note.set(String::from("cleared"))
    });
    let rows = Signal::new(Some(1usize));
    let wifi = Signal::new(false);
    wifi.follow(level.map(|level| *level > 0.5));
    let size = Signal::new(String::from("M"));
    let reset = {
        let (search, rows, level) = (search.clone(), rows.clone(), level.clone());
        move || {
            search.clear();
            rows.set(None);
            level.set(0.5);
        }
    };

    let shared = Search::new();
    shared.status.bind(&note);
    let fixed = Search::new();
    fixed.status.set(String::from("fixed"));

    let mut children: Vec<Box<dyn Node>> = vec![
        search.clone().into_node(),
        Text::new(
            searches
                .zip(&search.status)
                .map(|(n, last)| format!("{n} searches, last: {last}")),
        )
        .into_node(),
        shared.into_node(),
        fixed.into_node(),
        Slider::new(&level).into_node(),
        Text::new(level.map(|v| format!("volume {v}"))).into_node(),
        ListView::new(vec![
            String::from("a"),
            String::from("b"),
            String::from("c"),
        ])
        .selected(rows.clone())
        .height(60.0)
        .into_node(),
        Text::new(rows.map(|row| format!("row {}", row.map_or(-1, |i| i as i32)))).into_node(),
        Checkbox::new(&wifi).label("Wi-Fi").into_node(),
        Text::new(wifi.map(|on| String::from(if *on { "online" } else { "offline" }))).into_node(),
        Dropdown::new(size.clone(), vec![String::from("S"), String::from("M")]).into_node(),
        Text::new(&size).into_node(),
        Button::new("Reset").on_clicked(reset).into_node(),
    ];
    for word in ["x", "y"] {
        let edit = Signal::new(String::from(word));
        children.push(
            lipos::column![
                TextEdit::new(&edit),
                Text::new(edit.map(|text| format!("{text}!"))),
            ]
            .into_node(),
        );
    }
    children.push(
        When::new(
            searches.map(|n| *n > 0),
            Text::new(note.map(|note| format!("searched {note}"))),
        )
        .into_node(),
    );
    let root = FlexBox::column().hug().with_children(children);
    (root, (searches, level, search.status.clone()))
}
