// SPDX-License-Identifier: MIT OR Apache-2.0
//! Every `lipos-designs` design on the desktop: pick one and flip dark mode
//! while the window is open. `cargo run -p lipos-winit --example designs`

use lipos::prelude::*;
use lipos::theme::{Design, SystemPalette};
use lipos::widgets::{
    Checkbox, ComboBox, Dropdown, ProgressBar, RadioGroup, ScrollArea, Slider, SpinBox, Switch,
    TabWidget, TextEdit,
};

const DESIGNS: [(&str, &dyn Design); 5] = [
    ("Fluent", &lipos_designs::FLUENT),
    ("Material", &lipos_designs::MATERIAL),
    ("Cupertino", &lipos_designs::CUPERTINO),
    ("Lipos", &lipos_designs::LIPOS),
    ("Classic", &lipos_designs::CLASSIC),
];

fn names(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| String::from(*s)).collect()
}

/// The controls a look draws.
fn gallery() -> impl IntoNode {
    let mut rows = lipos::column![].gap(4.0);
    for i in 1..=12 {
        rows = rows.child(Text::new(format!("Row {i}")));
    }
    lipos::column![
        lipos::row![
            Dropdown::new(
                Signal::new(String::from("Two")),
                names(&["One", "Two", "Three"])
            ),
            ComboBox::new(
                Signal::new(String::from("Apple")),
                names(&["Apple", "Banana"])
            ),
        ]
        .gap(8.0),
        lipos::row![Button::new("Button"), Button::new("Another")].gap(8.0),
        lipos::row![
            Checkbox::new(true).label("Checked"),
            Checkbox::new(false).label("Off"),
            Switch::new(true).label("On"),
        ]
        .gap(12.0),
        RadioGroup::new(1, names(&["Alpha", "Beta", "Gamma"])).horizontal(),
        Slider::new(0.4),
        ProgressBar::new(0.6),
        TextEdit::new(String::from("Text field")),
        SpinBox::new(7),
        TabWidget::new(0)
            .tab("General", Text::new("General page"))
            .tab("About", Text::new("About page")),
        lipos::column![ScrollArea::new(rows)].height(90.0),
    ]
    .gap(8.0)
}

fn main() {
    let window = lipos_winit::Window::new("Lipos designs", (520, 660));
    let result = window.run_app(|renderer| {
        let picked = Signal::new(String::from(DESIGNS[0].0));
        let dark = Signal::new(false);
        let root = lipos::column![
            lipos::row![
                Dropdown::new(picked.clone(), names(&DESIGNS.map(|d| d.0))),
                Switch::new(dark.clone()).label("Dark"),
            ]
            .gap(16.0),
            gallery(),
        ]
        .gap(12.0)
        .padding(16.0);
        let mut app = App::with_fonts(root.into_node(), renderer, lipos_winit::system_fonts());
        app.set_font_size(14.0);
        app.follow_design(picked.map(|name| -> &'static dyn Design {
            DESIGNS
                .iter()
                .find(|(n, _)| *n == name.as_str())
                .map_or(DESIGNS[0].1, |d| d.1)
        }));
        app.follow_palette(dark.map(|d| {
            if *d {
                SystemPalette::Dark
            } else {
                SystemPalette::Light
            }
        }));
        app
    });
    if let Err(error) = result {
        eprintln!("{error}");
    }
}
