// SPDX-License-Identifier: MIT OR Apache-2.0
//! `widgets.lipos` written by hand with the Rust API.

use lipos::prelude::widget::*;
use lipos::widgets::{AlignContent, AlignItems, FlexItem, FlexWrap, Justify};

use crate::widgets::{draw, heights, intro_spans, on_input, pixels, rows};

/// The public properties: level, enabled, name, taps, size.
pub(crate) type State = (
    Signal<f32>,
    Signal<bool>,
    Signal<String>,
    Signal<i32>,
    Signal<String>,
);

fn strings(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| String::from(*s)).collect()
}

pub(crate) fn build() -> (impl IntoNode, State) {
    let level = Signal::new(0.5f32);
    let enabled = Signal::new(true);
    let name = Signal::new(String::from("Lipos"));
    let taps = Signal::new(0);
    let size = Signal::new(String::from("Medium"));
    let mode = Signal::new(String::from("Auto"));

    let tap = {
        let (taps, mode) = (taps.clone(), mode.clone());
        move || {
            taps.update(|n| *n += 1);
            let text = format!("Tapped {}", *taps.get());
            mode.set(text);
        }
    };
    let up = {
        let level = level.clone();
        // `get` borrows until the end of the statement: read first, then set.
        move || {
            let up = f32::min(*level.get() + 0.1, 1.0);
            level.set(up);
        }
    };
    let enable = {
        let enabled = enabled.clone();
        move |v: f32| enabled.set(v > 0.5)
    };
    let submit = {
        let mode = mode.clone();
        move |text: &str| mode.set(String::from(text))
    };
    let select = {
        let taps = taps.clone();
        move |index: usize| taps.set(index as i32)
    };
    let touch_tap = {
        let taps = taps.clone();
        move || taps.update(|n| *n += 1)
    };
    let drag = {
        let level = level.clone();
        move |p: Point| level.set(p.x + p.y)
    };
    let link = {
        let name = name.clone();
        move |url: &str| name.set(String::from(url))
    };

    let mut children: Vec<Box<dyn Node>> = vec![
        Text::new(name.map(|name| format!("Hello {name}!"))).into_node(),
        Text::new(&name).into_node(),
        Text::new("say \"hi\" \\ {braces}")
            .color(Color::rgb(255, 128, 0))
            .into_node(),
        Text::new(
            name.zip(&taps)
                .zip(&level)
                .map(|((name, taps), level)| format!("{name}: {taps} taps, level {level}")),
        )
        .into_node(),
        Text::new(taps.map(|taps| String::from(if *taps > 3 { "many" } else { "few" })))
            .color(Color::rgba(16, 32, 48, 64))
            .into_node(),
        Button::new("Tap").on_clicked(tap).into_node(),
        Button::new("Up").on_clicked(up).into_node(),
        ProgressBar::new(level.map(|level| *level * 2.0 - 0.5))
            .color(Color::rgb(0, 255, 0))
            .track(Color::rgb(51, 51, 51))
            .show_label()
            .into_node(),
        Slider::new(&level)
            .width(120.0)
            .on_changed(enable)
            .into_node(),
        Slider::new(level.map(|level| *level)).into_node(),
        Checkbox::new(&enabled)
            .label(enabled.map(|on| String::from(if *on { "On" } else { "Off" })))
            .on_toggled(|_| {})
            .into_node(),
        TextEdit::new(&name)
            .placeholder("Name")
            .width(200.0)
            .on_submitted(submit)
            .into_node(),
        ListView::new(strings(&["a", "b", "c"]))
            .item_height(20.0)
            .item_heights(heights())
            .selected(Signal::new(Some(1)))
            .width(100.0)
            .height(60.0)
            .on_selected(select)
            .into_node(),
        ListView::new(rows()).into_node(),
        Dropdown::new(size.clone(), strings(&["Small", "Medium", "Large"]))
            .width(160.0)
            .into_node(),
        Dropdown::new(Signal::new(String::from("x")), rows()).into_node(),
        lipos::row![
            Card::new(Text::new("card"))
                .padding(6.0)
                .background(Color::rgb(255, 255, 255))
                .border(Color::rgb(204, 204, 204)),
            Divider::horizontal().color(Color::rgb(136, 136, 136)),
            Space::new(4.0, 4.0),
        ]
        .gap(2.0)
        .into_node(),
        ScrollArea::new(Text::new("scrolled")).into_node(),
        TouchArea::new(Image::new(pixels()).width(16.0).height(8.0))
            .on_tapped(touch_tap)
            .on_dragged(drag)
            .into_node(),
        FlexBox::row()
            .item(
                FlexItem::grow(Text::new("a"), 1.0)
                    .shrink(0.0)
                    .min_size(10.0)
                    .max_size(90.0)
                    .align_self(AlignItems::Center),
            )
            .child(Text::new("b"))
            .with_children(["x", "y"].map(|word| Text::new(word).into_node()))
            .padding(2.0)
            .gap(4.0)
            .justify(Justify::Center)
            .align_items(AlignItems::Stretch)
            .align_content(AlignContent::SpaceBetween)
            .wrap(FlexWrap::Wrap)
            .into_node(),
        FlexBox::column().child(Text::new("c")).into_node(),
        Drawing::new(draw)
            .width(64.0)
            .height(32.0)
            .redraw(&level)
            .redraw(&taps)
            .on_event(on_input)
            .into_node(),
        RichText::new(intro_spans())
            .line_spacing(2.0)
            .color(Color::rgb(32, 32, 32))
            .on_link(link)
            .into_node(),
        Markdown::new(&name)
            .font_scale(1.25)
            .on_link(|_| {})
            .into_node(),
        Text::new(&mode).into_node(),
    ];
    for item in [1, 2] {
        children
            .push(Text::new(name.map(move |name| format!("Item {item} of {name}"))).into_node());
    }
    let on = enabled
        .zip(&level)
        .map(|(enabled, level)| *enabled && *level > 0.25);
    let untouched = taps.map(|taps| *taps == 0);
    children.push(
        When::new(on, Text::new("on"))
            .otherwise(When::new(untouched, Text::new("untouched")).otherwise(Text::new("off")))
            .into_node(),
    );
    // `Badge`: a component with a private `label` property.
    children.push(Text::new(Signal::new(String::from("new"))).into_node());

    let root = FlexBox::column()
        .hug()
        .with_children(children)
        .padding(8.0)
        .gap(4.0)
        .width(Length::Fill)
        .height(Length::Shrink);
    (root, (level, enabled, name, taps, size))
}
