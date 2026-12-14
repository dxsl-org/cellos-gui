// SPDX-License-Identifier: MIT OR Apache-2.0
//! A chat for screen readers: `cargo run -p lipos-winit --example a11y`,
//! then turn on Narrator or NVDA (Windows), VoiceOver (macOS) or Orca
//! (Linux). The history is a list of messages (each a list item holding
//! its Markdown blocks), the composer a text field and a Send button.
//!
//! With `--smoke` it checks the tree the app would send, then closes;
//! `--close-after MS` just closes after `MS` milliseconds and `--draft TEXT`
//! starts with `TEXT` typed (for a scripted screen-reader client).

use std::rc::Rc;

use lipos::access::AccessRole;
use lipos::model::{Model, VecModel};
use lipos::prelude::*;
use lipos::widgets::{Markdown, MessageList, ModelRows, TextEdit, Timer};
use lipos::Node;

#[derive(Clone)]
struct Message {
    key: u64,
    text: String,
}

fn main() -> Result<(), lipos_winit::Error> {
    let args: Vec<String> = std::env::args().collect();
    let smoke = args.iter().any(|a| a == "--smoke");
    let after = args
        .iter()
        .position(|a| a == "--close-after")
        .and_then(|i| args.get(i + 1)?.parse().ok())
        .or(smoke.then_some(1500));
    let draft = args
        .iter()
        .position(|a| a == "--draft")
        .and_then(|i| args.get(i + 1).cloned())
        .unwrap_or_default();
    lipos_winit::run_app("Lipos: accessible chat", (640, 560), move |renderer| {
        let close = Callback::<()>::new();
        let mut app = App::new(ui(after, &draft, close.clone()), renderer);
        let handle = app.close_handle();
        close.set(move |()| handle.close());
        if smoke {
            check(&mut app);
        }
        app
    })
}

fn ui(close_after: Option<i32>, draft: &str, close: Callback<()>) -> FlexBox {
    let messages = Rc::new(VecModel::from(vec![
        Message {
            key: 0,
            text: String::from("**Haily**: Hello! What can I do for you?"),
        },
        Message {
            key: 1,
            text: String::from("**You**: Summarise this week's notes."),
        },
        Message {
            key: 2,
            text: String::from(
                "**Haily**: Three things stood out:\n\n- the release moved to Friday\n- \
                 two bugs were fixed\n- the design review is on Monday",
            ),
        },
    ]));
    let rows = ModelRows::new(
        messages.clone(),
        |m: &Message| m.key,
        |m: &Message| -> Box<dyn Node> { Box::new(Markdown::new(m.text.clone())) },
    );
    let draft = Signal::new(String::from(draft));
    let send = {
        let draft = draft.clone();
        move || {
            let text = draft.get().trim().to_string();
            if text.is_empty() {
                return;
            }
            let key = messages.row_count() as u64;
            messages.push(Message {
                key,
                text: format!("**You**: {text}"),
            });
            draft.set(String::new());
        }
    };
    let composer = FlexBox::row()
        .item(FlexItem::grow(
            TextEdit::new(&draft).placeholder("Message Haily"),
            1.0,
        ))
        .child(Button::new("&Send").on_clicked(send));
    let mut column = FlexBox::column();
    if let Some(ms) = close_after {
        column = column.child(Timer::new(ms).on_triggered(move || {
            println!("a11y: closing");
            close.call(());
        }));
    }
    column
        .item(FlexItem::grow(MessageList::new(rows), 1.0))
        .child(composer)
}

/// What a screen reader would get: the messages as list items, the field
/// and the button. Building it here turns tracking on, as a reader would.
fn check(app: &mut App) {
    app.tick(&[]);
    let tree = app.access_tree();
    let count = |role| {
        tree.nodes
            .iter()
            .filter(|e| e.node.role == Some(role))
            .count()
    };
    println!(
        "a11y: {} nodes, {} list items, {} text fields, {} buttons",
        tree.nodes.len(),
        count(AccessRole::ListItem),
        count(AccessRole::TextInput),
        count(AccessRole::Button)
    );
}
