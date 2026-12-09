//! The Cellos `viui-demo` counter (same `.vi` source) above a Markdown pane,
//! in a desktop window: `cargo run --example counter`.

extern crate alloc;

use viui::prelude::*;

include!(concat!(env!("OUT_DIR"), "/counter.rs"));

const NOTES: &str = "# viUI on the desktop\n\n\
The counter above is compiled from `counter.vi`, the same file the \
Cellos demo cell uses. This pane is **Markdown**.\n\n\
- winit owns the window and the event loop\n\
- softbuffer presents the CPU frame\n";

fn main() {
    let result = viui_winit::run("viUI counter", (720, 360), || {
        viui::column![Counter::new(), markdown(NOTES)]
            .spacing(8.0)
            .into_node()
    });
    if let Err(error) = result {
        eprintln!("viui-winit: {error}");
        std::process::exit(1);
    }
}
