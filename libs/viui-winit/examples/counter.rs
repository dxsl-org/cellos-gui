//! The Cellos `viui-demo` counter (the same `.vi` markup, here inline through
//! `vi_design!`) beside a Markdown pane: `cargo run --example counter`.

extern crate alloc;

use viui::prelude::*;
use viui::vi_design;

vi_design!(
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

const NOTES: &str = "# viUI on the desktop\n\n\
The counter on the left is `.vi` markup, the same as the Cellos demo cell's. \
This pane is **Markdown**.\n\n\
- winit owns the window and the event loop\n\
- softbuffer presents the CPU frame\n";

fn main() {
    let result = viui_winit::run("viUI counter", (720, 360), || {
        viui::row![Counter::new(), scroll(markdown(NOTES))]
            .spacing(16.0)
            .into_node()
    });
    if let Err(error) = result {
        eprintln!("viui-winit: {error}");
        std::process::exit(1);
    }
}
