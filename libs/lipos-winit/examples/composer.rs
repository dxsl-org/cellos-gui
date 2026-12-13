// SPDX-License-Identifier: MIT OR Apache-2.0
//! A chat composer using the OS services: drop files on it, paste an image,
//! attach through the open dialog, pick where to save, and open a link in
//! the browser. `cargo run -p lipos-winit --example composer`.
//!
//! With `--smoke` it checks what it can unattended (the URL allow-list and
//! the clipboard image round trip through the real platform) and closes.

use std::rc::Rc;

use lipos::prelude::*;
use lipos::render::Bitmap;
use lipos::widgets::{DropArea, Image, Markdown, TextEdit};
use lipos::Platform;
use lipos_winit::dialog::FileDialog;

/// What the UI asks of the app once it exists.
#[derive(Clone, Default)]
struct Actions {
    paste: Callback<()>,
    attach: Callback<()>,
    save: Callback<()>,
    open_link: Callback<String>,
}

fn main() -> Result<(), lipos_winit::Error> {
    let smoke = std::env::args().any(|a| a == "--smoke");
    lipos_winit::Window::new("Lipos: composer", (560, 480)).run_app(move |renderer| {
        let actions = Actions::default();
        let files = Signal::new(Vec::<String>::new());
        let pasted: Signal<Option<Bitmap>> = Signal::new(None);
        let (close, check) = (Callback::<()>::new(), Callback::<()>::new());
        let mut app = App::new(
            ui(&actions, &files, &pasted, smoke, &close, &check),
            renderer,
        )
        .with_font(lipos_fonts::INTER_REGULAR, 16.0);
        let platform: Rc<dyn Platform> = app.platform();
        let attached = {
            let files = files.clone();
            app.channel(move |path: Option<String>| {
                if let Some(path) = path {
                    files.update(|f| f.push(path));
                }
            })
        };
        let saved = app.channel(|path: Option<String>| println!("composer: save to {path:?}"));
        actions.paste.set({
            let (platform, pasted) = (platform.clone(), pasted.clone());
            move |()| pasted.set(platform.clipboard_image())
        });
        actions.attach.set(move |()| {
            FileDialog::new()
                .title("Attach a file")
                .filter("Images", &["png", "jpg", "webp"])
                .open_file(attached.clone())
        });
        actions.save.set(move |()| {
            FileDialog::new()
                .file_name("note.md")
                .save_file(saved.clone())
        });
        actions.open_link.set({
            let platform = platform.clone();
            move |url| {
                let opened = platform.open_url(&url);
                println!("composer: open {url}: {opened}");
            }
        });
        // The adapter installs its platform once the app is built: check it
        // from a timer, after the first frame.
        check.set(move |()| {
            let refused = !platform.open_url("javascript:alert(1)");
            println!("composer: unknown schemes refused: {refused}");
            let image = Bitmap::from_bgra(2, 1, vec![0, 0, 255, 255, 255, 0, 0, 255]).expect("2×1");
            platform.set_clipboard_image(&image);
            let back = platform.clipboard_image();
            println!(
                "composer: clipboard image: {:?}",
                back.map(|b| (b.width(), b.height()))
            );
        });
        let handle = app.close_handle();
        close.set(move |()| handle.close());
        app
    })
}

fn ui(
    actions: &Actions,
    files: &Signal<Vec<String>>,
    pasted: &Signal<Option<Bitmap>>,
    smoke: bool,
    close: &Callback<()>,
    check: &Callback<()>,
) -> impl IntoNode {
    let a = actions.clone();
    let help = Markdown::new(String::from(
        "Drop files on the box, paste an image, or read [the Lipos docs](https://github.com/dxsl-org/lipos).",
    ))
    .on_link(move |url| a.open_link.call(url.to_string()));
    let list = files.map(|f| {
        if f.is_empty() {
            String::from("No attachments")
        } else {
            f.iter()
                .map(|p| format!("Attached: {p}"))
                .collect::<Vec<_>>()
                .join("\n")
        }
    });
    let dropped = files.clone();
    let editor = DropArea::new(lipos::column![
        TextEdit::new(String::new()).multiline(true).height(120.0),
        Text::new(list),
    ])
    .on_drop(move |paths| dropped.update(|f| f.extend(paths)));
    let (paste, attach, save) = (
        actions.paste.clone(),
        actions.attach.clone(),
        actions.save.clone(),
    );
    let (quit, check) = (close.clone(), check.clone());
    lipos::column![
        help,
        editor,
        lipos::row![
            Button::new("Paste image").on_clicked(move || paste.call(())),
            Button::new("Attach…").on_clicked(move || attach.call(())),
            Button::new("Save as…").on_clicked(move || save.call(())),
        ]
        .gap(8.0),
        Image::new(pasted),
        Timer::new(300)
            .repeat(false)
            .running(smoke)
            .on_triggered(move || check.call(())),
        Timer::new(1200)
            .repeat(false)
            .running(smoke)
            .on_triggered(move || {
                println!("composer: closing");
                quit.call(());
            }),
    ]
    .padding(12.0)
    .gap(10.0)
}
