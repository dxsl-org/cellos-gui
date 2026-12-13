// SPDX-License-Identifier: MIT OR Apache-2.0
//! A real window with the widgets a desktop settings screen uses: tabs, a
//! text field, a checkbox, a Close button. `cargo run -p lipos-winit
//! --example smoke`. With `LIPOS_SMOKE=1` it prints what it drew and closes
//! itself after a second, exiting 0: CI runs it on Linux, Windows and macOS.
//! It draws with the system fonts, and prints how many characters of its
//! Chinese, Japanese, Korean and emoji line no installed font draws.

use std::cell::Cell;

use lipos::prelude::*;

fn main() -> Result<(), lipos_winit::Error> {
    let auto_close: Option<i32> = std::env::var("LIPOS_SMOKE")
        .ok()
        .map(|v| v.parse().unwrap_or(1000));
    lipos_winit::Window::new("Lipos smoke", (480, 320))
        .min_size((320, 240))
        .centered(true)
        .run_app(move |renderer| {
            // Set once the app exists: what closes the window.
            let close: Callback<()> = Callback::new();
            let fonts = lipos_winit::system_fonts();
            let missing = fonts
                .shape(SCRIPTS, lipos::text::FontId::UI, 16.0)
                .glyphs
                .iter()
                .filter(|g| g.glyph == 0)
                .count();
            println!("smoke: {missing} characters of {SCRIPTS:?} have no font");
            let app = App::with_fonts(ui(auto_close, &close), renderer, fonts);
            let handle = app.close_handle();
            close.set(move |()| handle.close());
            app
        })
}

/// Characters only system fallback fonts draw.
const SCRIPTS: &str = "中文 日本語 한국어 🔥";

fn ui(auto_close: Option<i32>, close: &Callback<()>) -> impl IntoNode {
    let name = Signal::new(String::from("Tiếng Việt"));
    let (tab, on) = (Signal::new(0), Signal::new(true));
    // Prints the logical size it is drawn at, once.
    let reported = Cell::new(false);
    let probe = Drawing::new(move |cx, _| {
        if !reported.replace(true) {
            let (w, h) = (cx.canvas.width(), cx.canvas.height());
            println!("smoke: painted {w}x{h} logical");
        }
    })
    .width(1.0)
    .height(1.0);
    let page = lipos::column![
        TextEdit::new(&name),
        Checkbox::new(&on).label("Bật tiếng Việt"),
        Text::new(name.map(|n| format!("Xin chào, {n}"))),
        Text::new(SCRIPTS),
        probe,
    ]
    .padding(12.0)
    .gap(8.0);
    let tabs = TabWidget::new(&tab)
        .tab("Chung", page)
        .tab("Giới thiệu", Text::new("Lipos smoke test"));
    let on_button = close.clone();
    let on_timer = close.clone();
    lipos::column![
        tabs,
        Button::new("Đóng").on_clicked(move || on_button.call(())),
        Timer::new(auto_close.unwrap_or(1000))
            .repeat(false)
            .running(auto_close.is_some())
            .on_triggered(move || {
                println!("smoke: closing");
                on_timer.call(());
            }),
    ]
    .padding(8.0)
    .gap(8.0)
}
