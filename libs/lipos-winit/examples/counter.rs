//! The Cellos `viui-demo` counter (the same `.lps` markup, here inline through
//! `lps!`) beside a Markdown pane: `cargo run --example counter`.

extern crate alloc;

use lipos::lps;
use lipos::prelude::*;

lps!(
    r#"
component Counter {
    in-out property <int> count: 0;

    VerticalLayout {
        padding: 16px;
        spacing: 8px;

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
The counter on the left is `.lps` markup, the same as the Cellos demo cell's. \
This pane is **Markdown**.\n\n\
- winit owns the window and the event loop\n\
- softbuffer presents the CPU frame\n";

fn main() {
    let result = lipos_winit::run("Lipos counter", (720, 360), || {
        lipos::row![Counter::new(), scroll(markdown(NOTES))].gap(16.0)
    });
    if let Err(error) = result {
        eprintln!("lipos-winit: {error}");
        std::process::exit(1);
    }
}
