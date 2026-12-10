// SPDX-License-Identifier: MIT OR Apache-2.0
//! The data of the widget table (see `widgets.rs` for its shape).

use super::widgets::{Args, Call, Children, HandlerSpec, Kind, PropSpec, Slot, Widget, ALIGN};

const fn arg(name: &'static str, slot: Slot, default: Option<&'static str>) -> PropSpec {
    PropSpec {
        name,
        slot,
        call: Call::Arg(default),
    }
}

const fn method(name: &'static str, slot: Slot, method: &'static str) -> PropSpec {
    PropSpec {
        name,
        slot,
        call: Call::Method(method),
    }
}

const fn on(
    name: &'static str,
    method: &'static str,
    params: &'static [Kind],
    args: Args,
) -> HandlerSpec {
    HandlerSpec {
        name,
        method,
        params,
        args,
    }
}

const PADDING: PropSpec = method("padding", Slot::Fixed(Kind::Float), "padding");
const GAP: PropSpec = method("gap", Slot::Fixed(Kind::Float), "gap");
const WIDTH: PropSpec = method("width", Slot::Length, "width");
const HEIGHT: PropSpec = method("height", Slot::Length, "height");
const COLOR: PropSpec = method("color", Slot::Fixed(Kind::Color), "color");
const LINK: HandlerSpec = on("link", "on_link", &[Kind::Str], Args::Direct);

const STACK: &[PropSpec] = &[PADDING, GAP, WIDTH, HEIGHT];

const JUSTIFY: &[(&str, &str)] = &[
    ("start", "Start"),
    ("end", "End"),
    ("center", "Center"),
    ("space_between", "SpaceBetween"),
    ("space_around", "SpaceAround"),
    ("space_evenly", "SpaceEvenly"),
];
const ALIGN_CONTENT: &[(&str, &str)] = &[
    ("start", "Start"),
    ("end", "End"),
    ("center", "Center"),
    ("stretch", "Stretch"),
    ("space_between", "SpaceBetween"),
    ("space_around", "SpaceAround"),
];
const WRAP: &[(&str, &str)] = &[
    ("no_wrap", "NoWrap"),
    ("wrap", "Wrap"),
    ("wrap_reverse", "WrapReverse"),
];
const FLEX: &[PropSpec] = &[
    PADDING,
    GAP,
    WIDTH,
    HEIGHT,
    method("justify", Slot::Enum("Justify", JUSTIFY), "justify"),
    method(
        "align_items",
        Slot::Enum("AlignItems", ALIGN),
        "align_items",
    ),
    method(
        "align_content",
        Slot::Enum("AlignContent", ALIGN_CONTENT),
        "align_content",
    ),
    method("wrap", Slot::Enum("FlexWrap", WRAP), "wrap_mode"),
];

const fn widget(
    name: &'static str,
    builder: &'static str,
    props: &'static [PropSpec],
    handlers: &'static [HandlerSpec],
    children: Children,
) -> Widget {
    Widget {
        name,
        builder,
        props,
        handlers,
        children,
    }
}

pub(crate) const WIDGETS: &[Widget] = &[
    widget(
        "Column",
        "ui::column![",
        STACK,
        &[],
        Children::Stack("ui::column!["),
    ),
    widget("Row", "ui::row![", STACK, &[], Children::Stack("ui::row![")),
    widget("FlexRow", "ui::flex_row()", FLEX, &[], Children::Flex),
    widget("FlexColumn", "ui::flex_column()", FLEX, &[], Children::Flex),
    widget(
        "Text",
        "ui::text",
        &[arg("text", Slot::Value(Kind::Str), Some("\"\"")), COLOR],
        &[],
        Children::None,
    ),
    widget(
        "Button",
        "ui::button",
        &[arg("text", Slot::Fixed(Kind::Str), Some("\"\""))],
        &[on("clicked", "on_click", &[], Args::Direct)],
        Children::None,
    ),
    widget(
        "ProgressBar",
        "ui::progress",
        &[
            arg("value", Slot::Value(Kind::Float), Some("0.0")),
            COLOR,
            method("track", Slot::Fixed(Kind::Color), "track"),
            method("vertical", Slot::Flag, "vertical"),
            method("show_label", Slot::Flag, "with_label"),
        ],
        &[],
        Children::None,
    ),
    widget(
        "Slider",
        "ui::slider",
        &[arg("value", Slot::Bound(Kind::Float), Some("0.0")), WIDTH],
        &[on("changed", "on_change", &[Kind::Float], Args::Direct)],
        Children::None,
    ),
    widget(
        "Checkbox",
        "ui::checkbox",
        &[
            arg("checked", Slot::Bound(Kind::Bool), Some("false")),
            method("label", Slot::Value(Kind::Str), "label"),
        ],
        &[on("toggled", "on_toggle", &[Kind::Bool], Args::Direct)],
        Children::None,
    ),
    widget(
        "TextEdit",
        "ui::text_edit",
        &[
            arg("text", Slot::Bound(Kind::Str), Some("\"\"")),
            method("placeholder", Slot::Value(Kind::Str), "placeholder"),
            WIDTH,
        ],
        &[on("submitted", "on_submit", &[Kind::Str], Args::Direct)],
        Children::None,
    ),
    widget(
        "ListView",
        "ui::list",
        &[
            arg(
                "items",
                Slot::Value(Kind::StrList),
                Some("Vec::<String>::new()"),
            ),
            method("item_height", Slot::Fixed(Kind::Float), "item_height"),
            method("item_heights", Slot::RustValue, "item_heights"),
            method("selection", Slot::RustValue, "selected"),
            WIDTH,
            HEIGHT,
        ],
        &[on("selected", "on_select", &[Kind::Int], Args::Index)],
        Children::None,
    ),
    widget(
        "Dropdown",
        "ui::dropdown",
        &[
            arg(
                "selected",
                Slot::Signal(Kind::Str),
                Some("Signal::new(String::new())"),
            ),
            arg("items", Slot::Fixed(Kind::StrList), Some("Vec::new()")),
            WIDTH,
        ],
        &[],
        Children::None,
    ),
    widget("ScrollArea", "ui::scroll", &[], &[], Children::One),
    widget(
        "TouchArea",
        "ui::touch",
        &[],
        &[
            on("tapped", "on_tap", &[], Args::Direct),
            on(
                "dragged",
                "on_drag",
                &[Kind::Float, Kind::Float],
                Args::Point,
            ),
        ],
        Children::One,
    ),
    widget(
        "Card",
        "ui::card",
        &[
            PADDING,
            method("background", Slot::Fixed(Kind::Color), "bg"),
            method("border", Slot::Fixed(Kind::Color), "border"),
        ],
        &[],
        Children::One,
    ),
    widget("Divider", "ui::divider", &[COLOR], &[], Children::None),
    widget(
        "Space",
        "ui::space",
        &[
            arg("width", Slot::Fixed(Kind::Float), Some("0.0")),
            arg("height", Slot::Fixed(Kind::Float), Some("0.0")),
        ],
        &[],
        Children::None,
    ),
    widget(
        "Image",
        "ui::image",
        &[
            arg("pixels", Slot::RustValue, None),
            arg("width", Slot::Fixed(Kind::Count), Some("0")),
            arg("height", Slot::Fixed(Kind::Count), Some("0")),
        ],
        &[],
        Children::None,
    ),
    widget(
        "Drawing",
        "ui::drawing",
        &[
            arg("paint", Slot::Function, None),
            WIDTH,
            HEIGHT,
            method("redraw", Slot::Redraw, "redraw_on"),
            method("event", Slot::Function, "on_event"),
        ],
        &[],
        Children::None,
    ),
    widget(
        "RichText",
        "ui::rich_text",
        &[
            arg("spans", Slot::RustValue, None),
            method("line_spacing", Slot::Fixed(Kind::Float), "line_spacing"),
            COLOR,
        ],
        &[LINK],
        Children::None,
    ),
    widget(
        "Markdown",
        "ui::markdown",
        &[
            arg("text", Slot::Value(Kind::Str), Some("\"\"")),
            method("font_scale", Slot::Fixed(Kind::Float), "font_scale"),
        ],
        &[LINK],
        Children::None,
    ),
];

#[cfg(test)]
mod tests {
    use super::super::widgets::FLEX_CHILD;
    use super::WIDGETS;

    /// The fixture Lipos compiles and renders uses every widget, property and
    /// handler of the table, so each one is known to produce working Rust.
    #[test]
    fn the_widgets_fixture_covers_the_whole_table() {
        let fixture = include_str!("../../tests/fixtures/widgets.lps");
        let has = |needle: String| fixture.contains(&needle);
        for w in WIDGETS {
            assert!(
                has(format!("{} {{", w.name)),
                "fixture lacks widget {}",
                w.name
            );
            for p in w.props.iter().chain(FLEX_CHILD) {
                let set = has(format!("{}: ", p.name)) || has(format!("{} @= ", p.name));
                assert!(set, "fixture never sets {}.{}", w.name, p.name);
            }
            for h in w.handlers {
                let used = has(format!("{} => ", h.name)) || has(format!("{}(", h.name));
                assert!(used, "fixture never handles {}.{}", w.name, h.name);
            }
        }
    }
}
