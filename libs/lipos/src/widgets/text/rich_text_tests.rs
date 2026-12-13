// SPDX-License-Identifier: MIT OR Apache-2.0
//! `RichText` and paragraph layout: ported v1 tests plus the v2 cache and dirty rules.

extern crate alloc;
use alloc::{rc::Rc, string::String, vec, vec::Vec};
use core::cell::RefCell;

use super::paragraph::Paragraph;
use super::{RichText, TextSpan};
use crate::canvas::Color;
use crate::dirty::DirtyRect;
use crate::event::{Event, MouseButton};
use crate::font_context::FontContext;
use crate::layout::{Constraints, Point, Size};
use crate::node::{send, Node};
use crate::signal::Signal;
use crate::theme::{Theme, DARK_THEME, LIGHT_THEME};
use crate::widgets::style::test_support::{fills, lines, paint_node, text_color};

fn lay(node: &mut RichText, w: f32) -> Size {
    node.layout(
        Constraints::new(Point::ZERO, Size::new(w, 500.0)),
        &mut crate::layout::LayoutCx::new(&mut FontContext::default()),
    )
}

#[test]
fn text_span_constructors() {
    let plain = TextSpan::plain("Hello");
    assert_eq!(plain.text, "Hello");
    assert!(!plain.bold && !plain.code);
    assert!(TextSpan::bold("World").bold);
    let code = TextSpan::code("cargo check");
    assert!(code.code);
    assert_eq!(code.color, None);
    let link = TextSpan::link("CellOS", "https://cellos.org");
    assert_eq!(link.link.as_deref(), Some("https://cellos.org"));
}

#[test]
fn unstyled_spans_resolve_colours_from_the_theme() {
    for theme in [&LIGHT_THEME as &dyn Theme, &DARK_THEME] {
        let mut view = RichText::new(vec![
            TextSpan::plain("plain "),
            TextSpan::code("code "),
            TextSpan::link("link", "https://cellos.org"),
        ]);
        let buf = paint_node(&mut view, theme);
        // One run per span on the line, each with its own trailing space.
        assert_eq!(text_color(&buf, "plain "), Some(theme.text_primary()));
        assert_eq!(text_color(&buf, "code "), Some(theme.text_primary()));
        assert_eq!(fills(&buf)[0].1, theme.button_normal());
        assert_eq!(text_color(&buf, "link"), Some(theme.link()));
        assert_eq!(lines(&buf), [theme.link()]);

        let red = Color::rgb(200, 0, 0);
        let mut view = RichText::new(vec![TextSpan::plain("plain")]).color(red);
        assert_eq!(
            text_color(&paint_node(&mut view, theme), "plain"),
            Some(red)
        );
    }
}

#[test]
fn narrow_widths_wrap_into_rows() {
    let mut view = RichText::new(vec![
        TextSpan::plain("The quick brown fox jumps over the lazy dog."),
        TextSpan::code("fn main()"),
    ]);
    let size = lay(&mut view, 100.0);
    assert!(size.w <= 100.0);
    assert!(size.h > FontContext::default().line_height());
    let font = FontContext::default();
    let wrapped = Paragraph::new(&view.spans.get(), 100.0, 4.0, 16.0, font.fonts());
    assert!(wrapped.lines.len() >= 4, "{}", wrapped.lines.len());
}

#[test]
fn a_newline_starts_a_row() {
    let font = FontContext::default();
    let one = Paragraph::new(&[TextSpan::plain("a b")], 400.0, 4.0, 16.0, font.fonts());
    let two = Paragraph::new(&[TextSpan::plain("a\nb")], 400.0, 4.0, 16.0, font.fonts());
    assert!(two.size.h > one.size.h);
    assert_eq!(
        (two.lines.len(), two.runs[1].x, two.runs[1].line),
        (2, 0.0, 1)
    );
}

#[test]
fn the_wrap_is_cached_per_width() {
    let mut view = RichText::new(vec![TextSpan::plain("one two three four five six")]);
    lay(&mut view, 120.0);
    lay(&mut view, 120.0);
    assert_eq!(view.wraps(), 1, "same width must reuse the wrap");
    lay(&mut view, 60.0);
    assert_eq!(view.wraps(), 2, "a new width must re-wrap");
}

#[test]
fn a_same_size_edit_repaints_and_a_longer_one_relays_out() {
    // Monospaced (code), so swapping letters keeps the width: no kerning.
    let spans = Signal::new(vec![TextSpan::code("Ready")]);
    let mut view = RichText::new(&spans);
    lay(&mut view, 400.0);
    let dirty = Rc::new(RefCell::new(DirtyRect::new()));
    let _handles = view.collect_dirty_handles(dirty.clone());
    let mut font = FontContext::default();

    spans.set(vec![TextSpan::code("Reday")]);
    let probes = dirty.borrow_mut().take_measures();
    assert!(
        !probes.iter().any(|p| p.changed(&mut font)),
        "same width: repaint only"
    );

    spans.set(vec![TextSpan::code("Ready, steady, go")]);
    let probes = dirty.borrow_mut().take_measures();
    assert!(
        probes.iter().any(|p| p.changed(&mut font)),
        "wider text: relayout"
    );
    assert_eq!(view.wraps(), 3);
}

fn click(view: &mut impl Node, pos: Point) -> bool {
    let press = send(
        view,
        &Event::MousePress {
            pos,
            button: MouseButton::Left,
        },
    );
    let release = send(
        view,
        &Event::MouseRelease {
            pos,
            button: MouseButton::Left,
        },
    );
    press && release
}

#[test]
fn clicking_a_link_reports_its_url() {
    let seen: Rc<RefCell<Vec<String>>> = Rc::new(RefCell::new(Vec::new()));
    let sink = seen.clone();
    let mut view = RichText::new(vec![
        TextSpan::plain("see "),
        TextSpan::link("docs", "https://cellos.org/docs"),
    ])
    .on_link(move |url| sink.borrow_mut().push(String::from(url)));
    lay(&mut view, 400.0);
    assert!(
        !click(&mut view, Point::new(2.0, 8.0)),
        "plain text is not a link"
    );
    let link = Point::new(FontContext::default().measure("see ") + 4.0, 8.0);
    assert!(click(&mut view, link));
    assert_eq!(*seen.borrow(), ["https://cellos.org/docs"]);

    // Pressing a link and releasing elsewhere cancels.
    send(
        &mut view,
        &Event::MousePress {
            pos: link,
            button: MouseButton::Left,
        },
    );
    let away = Point::new(2.0, 8.0);
    send(
        &mut view,
        &Event::MouseRelease {
            pos: away,
            button: MouseButton::Left,
        },
    );
    assert_eq!(seen.borrow().len(), 1);
}

#[test]
fn a_link_handler_may_replace_the_spans() {
    let spans = Signal::new(vec![TextSpan::link("next", "page-2")]);
    let target = spans.clone();
    let mut view = RichText::new(&spans).on_link(move |url| {
        target.set(vec![TextSpan::plain(String::from(url))]);
    });
    lay(&mut view, 400.0);
    let dirty = Rc::new(RefCell::new(DirtyRect::new()));
    let _handles = view.collect_dirty_handles(dirty);
    assert!(click(&mut view, Point::new(4.0, 8.0)));
    assert_eq!(spans.get()[0].text, "page-2");
}

#[test]
fn hostile_sizes_and_long_lines_stay_bounded() {
    let font = FontContext::default();
    let huge = TextSpan::plain("big").size(1.0e9);
    let nan = TextSpan::plain("nan").size(f32::NAN);
    let both = Paragraph::new(&[huge, nan], 400.0, 4.0, 16.0, font.fonts());
    assert_eq!(both.runs.len(), 2);
    assert!(both.size.w.is_finite() && both.size.h.is_finite());

    let line: String = "word ".repeat(200_000); // 1 MB, one paragraph
    let wrapped = Paragraph::new(&[TextSpan::plain(line)], 800.0, 4.0, 16.0, font.fonts());
    assert!(wrapped.lines.len() > 1000);
    assert!(wrapped.lines.iter().all(|l| l.height > 0.0));
}

#[test]
fn struck_text_draws_a_line_in_its_colour() {
    let red = Color::rgb(200, 0, 0);
    let mut view = RichText::new(vec![TextSpan::strike("gone").color(red)]);
    assert_eq!(lines(&paint_node(&mut view, &LIGHT_THEME)), [red]);
}

#[test]
fn a_font_size_signal_lays_the_text_out_again() {
    let size = Signal::new(16.0f32);
    let mut view = RichText::new(vec![TextSpan::plain("Xin chào")]).font_size(&size);
    let small = lay(&mut view, 400.0);
    let dirty = Rc::new(RefCell::new(DirtyRect::new()));
    let _handles = view.collect_dirty_handles(dirty.clone());
    size.set(32.0);
    assert!(
        dirty.borrow_mut().take_layout_dirty(),
        "a new size asks for a layout"
    );
    let big = lay(&mut view, 400.0);
    assert!(big.h > small.h && big.w > small.w, "{small:?} → {big:?}");
    // Spans with their own size keep it.
    let mut fixed = RichText::new(vec![TextSpan::plain("x").size(12.0)]).font_size(40.0);
    assert!(lay(&mut fixed, 400.0).h < 30.0);
}
