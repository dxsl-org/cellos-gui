// SPDX-License-Identifier: MIT OR Apache-2.0
//! A long chat history in a `MessageList`: 5 000 Markdown messages, the last
//! one streaming in, a button to jump back to the end. `cargo run -p
//! lipos-winit --example chat_history`. Scroll up while it streams: the view
//! stays put; at the end it follows the reply.

use std::cell::Cell;
use std::rc::Rc;

use lipos::model::VecModel;
use lipos::prelude::*;
use lipos::widgets::{Markdown, MarkdownSource, MessageList, ModelRows, SelectableArea, Timer};
use lipos::Node;

/// One message: its key and either fixed text or the streaming reply.
#[derive(Clone)]
struct Message {
    key: u64,
    text: Option<String>,
}

const REPLY: &str = "Here is how the history works:\n\n\
    1. Rows are built only near the viewport.\n\
    2. Heights are guessed, then kept once measured.\n\
    3. The view is anchored to a row, so nothing jumps.\n\n\
    ```rust\nlet list = MessageList::new(ModelRows::new(model, key, build));\n```\n\n\
    | rows | built at once |\n|---:|---:|\n| 5 000 | about 20 |\n\n\
    Scroll up while this streams: the view stays where you left it.";

fn history() -> Vec<Message> {
    (0..5_000u64)
        .map(|i| {
            let lines = 1 + (i * 7919) % 12;
            let mut text = format!(
                "**{}** · message {i}\n\n",
                if i % 2 == 0 { "You" } else { "Haily" }
            );
            for l in 0..lines {
                text.push_str(&format!(
                    "Line {l}: some ordinary words, `code` and a [link](https://x.org).\n"
                ));
            }
            Message {
                key: i,
                text: Some(text),
            }
        })
        .collect()
}

fn main() -> Result<(), lipos_winit::Error> {
    lipos_winit::run("Lipos: chat history", (720, 800), ui)
}

/// The history, the streaming reply and the jump button.
pub fn ui() -> FlexBox {
    {
        let model = Rc::new(VecModel::from(history()));
        let reply = MarkdownSource::new("");
        model.push(Message {
            key: u64::MAX,
            text: None,
        });
        let streaming = reply.clone();
        let rows = ModelRows::new(
            model,
            |m: &Message| m.key,
            move |m: &Message| -> Box<dyn Node> {
                let body = match &m.text {
                    Some(text) => Markdown::new(text.clone()),
                    None => Markdown::from_source(&streaming),
                };
                Box::new(SelectableArea::new(body))
            },
        );
        let list = MessageList::new(rows);
        let handle = list.handle();
        let at = Rc::new(Cell::new(0usize));
        let tick = Timer::new(30).on_triggered(move || {
            let start = at.get();
            if start < REPLY.len() {
                let mut end = (start + 5).min(REPLY.len());
                while !REPLY.is_char_boundary(end) {
                    end += 1;
                }
                reply.append(&REPLY[start..end]);
                at.set(end);
            }
        });
        let at_bottom = handle.is_at_bottom();
        let jump = Button::new(at_bottom.map(|b| {
            if *b {
                "At the end".to_string()
            } else {
                "Jump to the end".to_string()
            }
        }))
        .on_clicked(move || handle.scroll_to_bottom());
        FlexBox::column()
            .child(tick)
            .item(FlexItem::grow(list, 1.0))
            .child(jump)
    }
}
