// SPDX-License-Identifier: MIT OR Apache-2.0
//! A list that changes while shown: `.lipos` list properties are models, rows
//! follow edits, and a `ListView` builds only the rows in view.
//! `cargo run --example todo`.

use lipos::lipos;

lipos!(
    r#"
struct Task {
    title: string,
    done: bool,
}

component Todo {
    pub property <[Task]> tasks: [
        Task { title: "Read the spec", done: true },
        Task { title: "Write a list", done: false },
    ];
    pub property <[string]> log;
    property <string> draft: "Ship it";

    Column {
        padding: 16px;
        gap: 8px;

        Text { text: "\{tasks.length} tasks"; }
        for t[i] in tasks {
            Row {
                gap: 8px;
                Checkbox {
                    checked: t.done;
                    label: "\{i + 1}. \{t.title}";
                    toggled(on) => {
                        t.done = on;
                        log.push(on ? "done: \{t.title}" : "undone: \{t.title}");
                    }
                }
                Button { text: "Remove"; clicked => { tasks.remove(i); } }
            }
        }
        Row {
            gap: 8px;
            TextEdit { text @= draft; width: 160px; }
            Button {
                text: "Add";
                clicked => {
                    tasks.push(Task { title: draft, done: false });
                    log.push("added: \{draft}");
                }
            }
        }
        Text { text: "History"; }
        ListView {
            item_height: 18px;
            height: 120px;
            for line in log {
                Text { text: line; }
            }
        }
    }
}
"#
);

fn main() {
    let result = lipos_winit::run("Lipos todo", (720, 480), || {
        let app = Todo::new();
        // Rust edits the same model the markup shows.
        app.log.value().push(String::from("started"));
        app
    });
    if let Err(error) = result {
        eprintln!("lipos-winit: {error}");
        std::process::exit(1);
    }
}
