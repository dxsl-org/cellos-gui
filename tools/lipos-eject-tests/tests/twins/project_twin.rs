// SPDX-License-Identifier: MIT OR Apache-2.0
//! `fixtures/project` (`rows.lipos` + `app.lipos`) written by hand: the record
//! types are the generated ones, the components are Rust. `Page` builds its
//! tree late, around the children its user gives (`TreeSlot::deferred`).

use lipos::prelude::widget::*;

use crate::project::{Contact, Point, Status};

#[derive(Clone)]
struct ContactRow {
    contact: Signal<Contact>,
    picked: Callback<(Contact,)>,
    tree: TreeSlot,
}

impl ContactRow {
    fn new(contact: Contact) -> Self {
        let contact = Signal::new(contact);
        let picked = Callback::<(Contact,)>::new();
        let pick = {
            let (contact, picked) = (contact.clone(), picked.clone());
            move || picked.call((contact.value(),))
        };
        let tree = lipos::row![
            Text::new(contact.map(|c| c.name.clone())),
            Text::new(contact.map(|c| {
                String::from(if c.status == Status::Online {
                    "online"
                } else {
                    "away"
                })
            })),
            Button::new("Pick").on_clicked(pick),
        ];
        Self {
            contact,
            picked,
            tree: TreeSlot::new(tree),
        }
    }
}

impl IntoNode for ContactRow {
    fn into_node(self) -> Box<dyn Node> {
        self.tree.into_node()
    }
}

/// `Page`: a title, then its user's children.
fn page(title: &str, children: Vec<Box<dyn Node>>) -> impl IntoNode {
    let title = Signal::new(String::from(title));
    let tree = TreeSlot::deferred(move |children| {
        let mut items = vec![Text::new(&title).into_node()];
        items.extend(children);
        FlexBox::column().hug().with_children(items).into_node()
    });
    tree.set_children(children);
    tree
}

pub(crate) fn app() -> (impl IntoNode, (Signal<Contact>, Signal<Point>)) {
    let chosen = Signal::new(Contact::default());
    let at = Signal::new(Point {
        x: 1.5,
        ..Point::default()
    });

    let row = ContactRow::new(Contact {
        name: String::from("Ann"),
        status: Status::Online,
    });
    let _ = &row.contact;
    row.picked.set({
        let chosen = chosen.clone();
        move |(c,)| chosen.set(c)
    });
    let away = {
        let (chosen, at) = (chosen.clone(), at.clone());
        move || {
            chosen.update(|c| c.status = Status::Away);
            at.update(|p| p.x += 1.0);
        }
    };
    let mut children: Vec<Box<dyn Node>> = vec![
        row.into_node(),
        Text::new(chosen.map(|c| format!("chosen: {}", c.name))).into_node(),
        Button::new("Away").on_clicked(away).into_node(),
        Text::new(chosen.map(|c| {
            String::from(if c.status == Status::Away {
                "away"
            } else {
                "here"
            })
        }))
        .into_node(),
        Text::new(at.map(|p| format!("x {}", p.x))).into_node(),
    ];
    for name in ["Bob", "Cy"] {
        children.push(Text::new(name).into_node());
    }
    let root = lipos::column![page("Contacts", children), page("Empty", Vec::new())];
    (root, (chosen, at))
}
