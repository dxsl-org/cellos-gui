// SPDX-License-Identifier: MIT OR Apache-2.0
//! The widgets `.lps` knows: one entry per widget, naming its builder call,
//! every property with the kind of value it takes, its handlers and what
//! children it holds. Checking and code generation both read this table, so
//! a widget cannot be accepted and then mis-emitted.

/// Value types a widget property takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    Int,
    Float,
    Str,
    Bool,
    Color,
    /// A list of strings (`Vec<String>`).
    StrList,
    /// A pixel count (`u32`) given as an int.
    Count,
}

/// How a property's value reaches the builder.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Slot {
    /// `impl Into<Value<T>>`: follows the properties it reads.
    Value(Kind),
    /// A `Value` the widget writes edits into: `@=` shares a property with it,
    /// `:` gives it a copy that follows the property.
    Bound(Kind),
    /// A `Signal<T>` the widget writes into: `@=` a property, or a constant.
    Signal(Kind),
    /// A value computed once, when the widget is built.
    Fixed(Kind),
    /// `impl Into<Length>`: a length in px, `fill` or `shrink`.
    Length,
    /// `true` calls the method; `false` leaves it out.
    Flag,
    /// A keyword naming a variant of the Rust enum: `(enum, [(keyword, variant)])`.
    Enum(&'static str, &'static [(&'static str, &'static str)]),
    /// A Rust function: its name (`paint: draw;`) or `rust { .. }`.
    Function,
    /// A Rust value: a function called with no arguments, or `rust { .. }`.
    RustValue,
    /// Properties whose changes repaint the widget.
    Redraw,
}

/// Where a property goes in the builder expression.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Call {
    /// A constructor argument, in table order; the code used when it is not
    /// set (`None`: it must be set).
    Arg(Option<&'static str>),
    /// `.method(value)`
    Method(&'static str),
}

#[derive(Debug)]
pub(crate) struct PropSpec {
    pub name: &'static str,
    pub slot: Slot,
    pub call: Call,
}

/// How the builder's callback arguments become the handler's parameters.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Args {
    /// One argument per parameter, as given.
    Direct,
    /// A `usize` index, as an int.
    Index,
    /// A `Point`, as two floats `(x, y)`.
    Point,
}

#[derive(Debug)]
pub(crate) struct HandlerSpec {
    pub name: &'static str,
    pub method: &'static str,
    pub params: &'static [Kind],
    pub args: Args,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Children {
    None,
    /// Exactly one child node (several are stacked in a column).
    One,
    /// Any number, stacked by this macro (`ui::column![`).
    Stack(&'static str),
    /// Flex items: `.child(..)` / `.item(..)`, with the flex child properties.
    Flex,
}

#[derive(Debug)]
pub(crate) struct Widget {
    pub name: &'static str,
    pub builder: &'static str,
    pub props: &'static [PropSpec],
    pub handlers: &'static [HandlerSpec],
    pub children: Children,
}

pub(crate) fn find(name: &str) -> Option<&'static Widget> {
    super::widget_table::WIDGETS.iter().find(|w| w.name == name)
}

/// What an old or familiar name is called in `.lps`.
pub(crate) fn rename_hint(name: &str) -> Option<&'static str> {
    Some(match name {
        "VerticalLayout" | "VBox" => "Column",
        "HorizontalLayout" | "HBox" => "Row",
        "HFlex" | "FlexBox" => "FlexRow",
        "VFlex" => "FlexColumn",
        "Label" => "Text",
        "Progress" => "ProgressBar",
        "CheckBox" => "Checkbox",
        "TextInput" => "TextEdit",
        "List" => "ListView",
        "ScrollView" => "ScrollArea",
        "Canvas" => "Drawing",
        "DropDown" => "Dropdown",
        "spacing" => "gap",
        _ => return None,
    })
}

/// Widgets that exist in Lipos but are built in Rust.
pub(crate) fn rust_only(name: &str) -> bool {
    matches!(name, "Dialog" | "Toast" | "LineChart" | "BarChart")
}

pub(crate) const ALIGN: &[(&str, &str)] = &[
    ("start", "Start"),
    ("end", "End"),
    ("center", "Center"),
    ("stretch", "Stretch"),
];

/// Properties every child of a flex container takes.
pub(crate) const FLEX_CHILD: &[PropSpec] = &[
    PropSpec {
        name: "grow",
        slot: Slot::Fixed(Kind::Float),
        call: Call::Method(""),
    },
    PropSpec {
        name: "shrink",
        slot: Slot::Fixed(Kind::Float),
        call: Call::Method("shrink"),
    },
    PropSpec {
        name: "min_size",
        slot: Slot::Fixed(Kind::Float),
        call: Call::Method("with_min"),
    },
    PropSpec {
        name: "max_size",
        slot: Slot::Fixed(Kind::Float),
        call: Call::Method("max_size"),
    },
    PropSpec {
        name: "align_self",
        slot: Slot::Enum("AlignItems", ALIGN),
        call: Call::Method("align_self"),
    },
];
