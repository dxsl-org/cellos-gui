// SPDX-License-Identifier: MIT OR Apache-2.0
//! Windows opened at runtime on one `Host`: `cargo run --example two_windows`.
//! The first window's button opens another window, each with its own app;
//! each closes on its own, and closing the last one ends the program. The
//! first window draws its own frame (title bar, buttons, resize edges); the
//! others keep the system's.
//!
//! With `--smoke` it runs unattended and exits 0: the first window opens a
//! second one, which closes itself, then the first closes.

use lipos::prelude::*;
use lipos::widgets::{AlignItems, DragRegion, FlexItem, ResizeBorder, TitleBarButtons};
use lipos_winit::{Host, Window, WindowHandle, WindowOpener};

fn main() -> Result<(), lipos_winit::Error> {
    let smoke = std::env::args().any(|a| a == "--smoke");
    let host = Host::new();
    let opener = host.opener();
    host.opener().open_app(
        Window::new("Main", (360, 280)).decorations(false),
        move |renderer| closable(renderer, move |close| main_ui(opener, smoke, close)),
    );
    host.run()
}

/// An `App` whose tree gets the `Callback` that closes its window.
fn closable<N: IntoNode>(
    renderer: Box<dyn lipos::render::Renderer>,
    ui: impl FnOnce(Callback<()>) -> N,
) -> App {
    let close: Callback<()> = Callback::new();
    let app = App::new(ui(close.clone()), renderer).with_font(lipos_fonts::INTER_REGULAR, 16.0);
    let handle = app.close_handle();
    close.set(move |()| handle.close());
    app
}

fn main_ui(opener: WindowOpener, smoke: bool, close: Callback<()>) -> impl IntoNode {
    let opened = Signal::new(0u32);
    let last: Signal<Option<WindowHandle>> = Signal::new(None);
    let open = {
        let (opened, last) = (opened.clone(), last.clone());
        move || {
            opened.update(|n| *n += 1);
            let n = opened.value();
            let window = Window::new(format!("Window {n}"), (320, 160));
            let handle = opener.open_app(window, move |renderer| {
                closable(renderer, move |close| second_ui(n, smoke, close))
            });
            println!("two_windows: opening window {n}");
            last.set(Some(handle));
        }
    };
    let on_click = open.clone();
    let report = move || {
        let id = last.get().as_ref().and_then(WindowHandle::id);
        println!("two_windows: window created: {}", id.is_some());
    };
    let on_close = close.clone();
    let title_close = close.clone();
    // A Fluent title bar (WinUI 3): as tall as the buttons, 12-px title text
    // 16 px in from the left edge.
    let caption = FlexBox::row()
        .height(TitleBarButtons::HEIGHT)
        .align_items(AlignItems::Center)
        .child(FlexBox::row().width(16.0))
        .child(Text::new("Main").font_size(12.0));
    let title_bar = FlexBox::row()
        .height(TitleBarButtons::HEIGHT)
        .align_items(AlignItems::Stretch)
        .item(FlexItem::grow(DragRegion::new(caption), 1.0))
        .child(TitleBarButtons::new().on_close(move || title_close.call(())));
    let body = lipos::column![
        Text::new(opened.map(|n| format!("Windows opened: {n}"))),
        Button::new("Open a window").on_clicked(on_click),
        Button::new("Close").on_clicked(move || on_close.call(())),
        Timer::new(300)
            .repeat(false)
            .running(smoke)
            .on_triggered(open),
        Timer::new(1000)
            .repeat(false)
            .running(smoke)
            .on_triggered(report),
        Timer::new(1500)
            .repeat(false)
            .running(smoke)
            .on_triggered(move || {
                println!("two_windows: closing main");
                close.call(());
            }),
    ]
    .padding(12.0)
    .gap(8.0);
    ResizeBorder::new(lipos::column![title_bar, body])
}

fn second_ui(n: u32, smoke: bool, close: Callback<()>) -> impl IntoNode {
    let on_close = close.clone();
    lipos::column![
        Text::new(format!("Window {n}: its own app.")),
        Button::new("Close").on_clicked(move || on_close.call(())),
        Timer::new(400)
            .repeat(false)
            .running(smoke)
            .on_triggered(move || {
                println!("two_windows: closing window {n}");
                close.call(());
            }),
    ]
    .padding(12.0)
    .gap(8.0)
}
