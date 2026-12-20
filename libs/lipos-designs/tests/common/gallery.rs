// SPDX-License-Identifier: MIT OR Apache-2.0
//! The widgets a look paints, in a column, and the frames of one design in
//! one palette: idle, a focused field, a hovered button, a pressed button, an
//! open drop-down. Shared by the golden test and the `gallery` example.

use lipos::event::{Event, MouseButton};
use lipos::layout::Point;
use lipos::prelude::*;
use lipos::testing::Harness;
use lipos::theme::{Design, SystemPalette};
use lipos::widgets::{
    Button, Checkbox, ComboBox, Dropdown, ProgressBar, RadioGroup, ScrollArea, Slider, SpinBox,
    Switch, TabWidget, TextEdit,
};

/// The gallery's size in logical pixels.
pub const SIZE: (u32, u32) = (480, 560);

fn names(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| String::from(*s)).collect()
}

/// Every control a look draws, in two states where it has them.
pub fn gallery() -> impl IntoNode {
    let rows = (1..=12)
        .map(|i| Text::new(format!("Row {i}")))
        .collect::<Vec<_>>();
    let mut list = lipos::column![].gap(4.0);
    for row in rows {
        list = list.child(row);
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
        lipos::row![
            Button::new("Button"),
            Button::new("Press me"),
            Button::new("Focus")
        ]
        .gap(8.0),
        lipos::row![
            Checkbox::new(true).label("Checked"),
            Checkbox::new(false).label("Off"),
            Switch::new(true).label("On"),
            Switch::new(false).label("Off"),
        ]
        .gap(12.0),
        RadioGroup::new(1, names(&["Alpha", "Beta", "Gamma"])).horizontal(),
        Slider::new(0.4),
        ProgressBar::new(0.6),
        TextEdit::new(String::from("Text field")),
        lipos::row![SpinBox::new(7)].gap(8.0),
        TabWidget::new(0)
            .tab("General", Text::new("General page"))
            .tab("About", Text::new("About page")),
        lipos::column![ScrollArea::new(list)].height(90.0),
    ]
    .gap(8.0)
    .padding(8.0)
}

/// Where the gallery's controls are (logical pixels, after layout).
/// (The gallery's padding moves everything 8 px right and down.)
const BUTTON: (f32, f32) = (38.0, 60.0);
const PRESSED: (f32, f32) = (128.0, 60.0);
const DROPDOWN: (f32, f32) = (48.0, 22.0);
/// Tab presses from nothing focused to the text field (its place in the
/// focus order; control heights differ between designs, the order does not).
const TABS_TO_FIELD: usize = 11;

/// The frames of `design` in `palette`: idle, focused field, hovered button,
/// pressed button, open drop-down.
pub fn frames(design: &'static dyn Design, palette: SystemPalette) -> Vec<Vec<u8>> {
    frames_at_scale(design, palette, 1.0)
}

/// Like [`frames`] on a HiDPI scale `scale`, rendered on the CPU.
#[allow(dead_code)]
pub fn frames_at_scale(
    design: &'static dyn Design,
    palette: SystemPalette,
    scale: f32,
) -> Vec<Vec<u8>> {
    let phys = (
        (SIZE.0 as f32 * scale).round() as u32,
        (SIZE.1 as f32 * scale).round() as u32,
    );
    let mut ui = Harness::with_scale(gallery(), phys, scale);
    drive_gallery(&mut ui, design, palette, scale)
}

/// Like [`frames_at_scale`] on any custom [`lipos::render::Renderer`].
#[allow(dead_code)]
pub fn frames_with<R: lipos::render::Renderer + 'static>(
    design: &'static dyn Design,
    palette: SystemPalette,
    scale: f32,
    make_renderer: impl FnOnce((u32, u32)) -> (R, fn(&R) -> Vec<u8>),
) -> Vec<Vec<u8>> {
    let phys = (
        (SIZE.0 as f32 * scale).round() as u32,
        (SIZE.1 as f32 * scale).round() as u32,
    );
    let (renderer, read) = make_renderer(phys);
    let mut ui = Harness::with_renderer(gallery(), renderer, scale, read);
    drive_gallery(&mut ui, design, palette, scale)
}

fn drive_gallery(
    ui: &mut Harness,
    design: &'static dyn Design,
    palette: SystemPalette,
    scale: f32,
) -> Vec<Vec<u8>> {
    ui.app().set_design(design);
    ui.app().follow_palette(Signal::new(palette));
    let mut out = vec![ui.frame()];
    for _ in 0..TABS_TO_FIELD {
        ui.press(KeyCode::Tab);
    }
    out.push(ui.frame());
    ui.hover(BUTTON.0 * scale, BUTTON.1 * scale);
    out.push(ui.frame());
    let pos = Point::new(PRESSED.0 * scale, PRESSED.1 * scale);
    ui.send(&[
        Event::MouseMove { pos },
        Event::MousePress {
            pos,
            button: MouseButton::Left,
        },
    ]);
    out.push(ui.frame());
    ui.send(&[Event::MouseRelease {
        pos,
        button: MouseButton::Left,
    }]);
    ui.click(DROPDOWN.0 * scale, DROPDOWN.1 * scale);
    out.push(ui.frame());
    out
}

/// The designs this build has, by name.
pub fn designs() -> Vec<(&'static str, &'static dyn Design)> {
    let all: [Option<(&'static str, &'static dyn Design)>; 5] = [
        #[cfg(feature = "classic")]
        Some(("classic", &lipos_designs::CLASSIC)),
        #[cfg(not(feature = "classic"))]
        None,
        #[cfg(feature = "cupertino")]
        Some(("cupertino", &lipos_designs::CUPERTINO)),
        #[cfg(not(feature = "cupertino"))]
        None,
        #[cfg(feature = "fluent")]
        Some(("fluent", &lipos_designs::FLUENT)),
        #[cfg(not(feature = "fluent"))]
        None,
        #[cfg(feature = "lipos")]
        Some(("lipos", &lipos_designs::LIPOS)),
        #[cfg(not(feature = "lipos"))]
        None,
        #[cfg(feature = "material")]
        Some(("material", &lipos_designs::MATERIAL)),
        #[cfg(not(feature = "material"))]
        None,
    ];
    all.into_iter().flatten().collect()
}
