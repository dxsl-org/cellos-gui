// SPDX-License-Identifier: MIT OR Apache-2.0
//! The Cellos `viui-demo` counter (the same `.lipos` markup, here inline through
//! `lipos!`) and a dropdown, beside a Markdown pane: `cargo run --example counter`.

use lipos::lipos;
use lipos::prelude::*;

lipos!(
    r#"
component Counter {
    pub property <int> count: 0;

    Column {
        padding: 16px;
        gap: 8px;

        Text { text: "Count: \{count}"; }
        Button {
            text: "Increment";
            clicked => { count += 1; }
        }
    }
}
"#
);

const NOTES: &str = "# Lipos on the desktop\n\n\
The counter on the left is `.lipos` markup, the same as the Cellos demo cell's. \
This pane is **Markdown**.\n\n\
- winit owns the window and the event loop\n\
- softbuffer presents the CPU frame\n";

fn main() {
    let result = lipos_winit::run("Lipos counter", (720, 360), || {
        let size = Signal::new(String::from("Medium"));
        let sizes = ["Small", "Medium", "Large"].map(String::from).to_vec();
        let left = lipos::column![Counter::new(), Dropdown::new(size, sizes)].gap(8.0);
        lipos::row![left, ScrollArea::new(Markdown::new(NOTES))].gap(16.0)
    });
    if let Err(error) = result {
        eprintln!("lipos-winit: {error}");
        std::process::exit(1);
    }
}
