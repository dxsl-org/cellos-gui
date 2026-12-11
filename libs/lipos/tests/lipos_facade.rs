// SPDX-License-Identifier: MIT OR Apache-2.0
//! Every name `__lipos` gives generated code is the item a public path names,
//! so ejected code can be rewritten against the public API and hidden items
//! never leak through generated code. Each line fails to compile if the two
//! paths name different items.

use lipos::__lipos;

fn same<T>(x: T) -> T {
    x
}

#[test]
fn the_lipos_facade_names_only_public_items() {
    let _: fn(__lipos::Length) -> lipos::layout::Length = same;
    let _: fn(__lipos::Color) -> lipos::render::Color = same;
    let _: fn(__lipos::AlignContent) -> lipos::widgets::AlignContent = same;
    let _: fn(__lipos::AlignItems) -> lipos::widgets::AlignItems = same;
    let _: fn(__lipos::FlexItem) -> lipos::widgets::FlexItem = same;
    let _: fn(__lipos::FlexWrap) -> lipos::widgets::FlexWrap = same;
    let _: fn(__lipos::Justify) -> lipos::widgets::Justify = same;
    let _: fn(__lipos::TextSpan) -> lipos::widgets::TextSpan = same;
    let _: fn(__lipos::Signal<i32>) -> lipos::Signal<i32> = same;
    let _: fn(Box<dyn __lipos::Node>) -> Box<dyn lipos::Node> = same;
    fn into_node<T: __lipos::IntoNode>(x: T) -> Box<dyn lipos::Node> {
        lipos::IntoNode::into_node(x)
    }
    let _ = into_node(lipos::widgets::Space::new(1.0, 1.0));
    // `ui` is the widget module plus the stacking macros.
    let _: fn(__lipos::ui::Button) -> lipos::widgets::Button = same;
    let _: fn(__lipos::ui::FlexBox) -> lipos::widgets::FlexBox = same;
    let _: lipos::widgets::FlexBox = __lipos::ui::column![__lipos::ui::Text::new("a")];
    let _: lipos::widgets::FlexBox = __lipos::ui::row![lipos::widgets::Text::new("b")];
}
