// SPDX-License-Identifier: MIT OR Apache-2.0
//! `TextEdit` with right-to-left text. The bundled fonts have no Hebrew
//! glyphs, so these check offsets and positions, not pixels.
use super::*;
use crate::event::{Event, KeyCode, Modifiers, MouseButton};
use crate::node::send;
use crate::prelude::*;
use crate::theme::LIGHT_THEME;
use crate::widgets::style::test_support::{fills, paint_node};
use alloc::vec;

/// "abc " (0..4), שלום (4..12, right to left), " def" (12..16).
const MIXED: &str = "abc שלום def";
const SHIFT: Modifiers = Modifiers::new(true, false, false, false);

fn field(text: &str) -> (TextEdit, Signal<String>) {
    let text = Signal::new(String::from(text));
    let mut edit = TextEdit::new(&text);
    send(&mut edit, &Event::Focus);
    paint_node(&mut edit, &LIGHT_THEME);
    (edit, text)
}

/// Press `key` and paint, as a frame would, so the view follows the text.
fn press(edit: &mut TextEdit, key: KeyCode, modifiers: Modifiers) -> usize {
    send(edit, &Event::KeyPress { key, modifiers });
    paint_node(edit, &LIGHT_THEME);
    edit.editor.borrow().cursor
}

#[test]
fn typed_hebrew_is_stored_in_typing_order_and_shown_from_the_right() {
    let (mut edit, text) = field("");
    for c in "שלום".chars() {
        send(&mut edit, &Event::Char(c));
    }
    paint_node(&mut edit, &LIGHT_THEME);
    assert_eq!(&*text.get(), "שלום");
    let view = edit.view.borrow();
    let line = &view.layout.lines[0];
    assert!(line.run.is_rtl());
    // The line sits at the right of the field; the text starts at its right.
    let right = view.line_x[0] + line.run.width;
    assert!(view.line_x[0] > 100.0, "right aligned: {}", view.line_x[0]);
    assert_eq!(view.caret(0).x, right);
    assert_eq!(view.caret("שלום".len()).x, view.line_x[0]);
    assert_eq!(edit.editor.borrow().cursor, "שלום".len());
}

#[test]
fn arrow_keys_move_the_caret_visually_through_mixed_text() {
    let (mut edit, _) = field(MIXED);
    press(&mut edit, KeyCode::Home, Modifiers::NONE);
    let mut walk = vec![0];
    for _ in 0..13 {
        walk.push(press(&mut edit, KeyCode::Right, Modifiers::NONE));
    }
    // Through the Hebrew word the offsets fall while the caret goes right;
    // at the end it stays.
    assert_eq!(walk, [0, 1, 2, 3, 4, 10, 8, 6, 12, 13, 14, 15, 16, 16]);
    let xs: Vec<f32> = walk
        .iter()
        .map(|&at| edit.view.borrow().caret(at).x)
        .collect();
    assert!(xs[..13].windows(2).all(|w| w[0] < w[1]), "{xs:?}");
    let mut back = Vec::new();
    for _ in 0..12 {
        back.push(press(&mut edit, KeyCode::Left, Modifiers::NONE));
    }
    assert_eq!(back, [15, 14, 13, 12, 6, 8, 10, 4, 3, 2, 1, 0]);
    // Home and End stay logical.
    assert_eq!(press(&mut edit, KeyCode::End, Modifiers::NONE), MIXED.len());
    assert_eq!(press(&mut edit, KeyCode::Home, Modifiers::NONE), 0);
}

#[test]
fn a_selection_across_a_direction_change_paints_one_box_per_piece() {
    let (mut edit, _) = field(MIXED);
    edit.editor.borrow_mut().move_to(MIXED, 2, false);
    press(&mut edit, KeyCode::Right, SHIFT);
    press(&mut edit, KeyCode::Right, SHIFT);
    assert_eq!(press(&mut edit, KeyCode::Right, SHIFT), 10);
    assert_eq!(edit.editor.borrow().selection(), 2..10);
    let buf = paint_node(&mut edit, &LIGHT_THEME);
    let fill = LIGHT_THEME.accent().with_alpha(90);
    let boxes: Vec<_> = fills(&buf).into_iter().filter(|f| f.1 == fill).collect();
    // "c " on the left, then the first three Hebrew letters: the right part
    // of the word, apart from its last letter on the left.
    assert_eq!(boxes.len(), 2, "{boxes:?}");
    let view = edit.view.borrow();
    let o = edit.origin();
    assert_eq!(boxes[0].0.x, o.x + view.caret(2).x);
    assert_eq!(boxes[1].0.x + boxes[1].0.w, o.x + view.caret(12).x);
}

#[test]
fn a_click_on_mixed_text_lands_on_the_caret_position_under_it() {
    let (mut edit, text) = field(MIXED);
    let stops = edit.view.borrow().stops[0].clone();
    for (at, x) in stops {
        let o = edit.origin();
        let pos = Point::new(o.x + x, o.y + 4.0);
        let button = MouseButton::Left;
        send(&mut edit, &Event::MousePress { pos, button });
        send(&mut edit, &Event::MouseRelease { pos, button });
        assert_eq!(edit.editor.borrow().cursor, at, "x {x}");
    }
    // Typing where the Hebrew word starts inserts there in logical order.
    edit.editor.borrow_mut().move_to(MIXED, 4, false);
    send(&mut edit, &Event::Char('ה'));
    assert_eq!(&*text.get(), "abc השלום def");
}

#[test]
fn an_empty_right_to_left_field_starts_at_the_right() {
    let text = Signal::new(String::new());
    let mut edit = TextEdit::new(&text).direction(TextDirection::RightToLeft);
    send(&mut edit, &Event::Focus);
    paint_node(&mut edit, &LIGHT_THEME);
    let caret = edit.view.borrow().caret(0);
    let inner = edit.bounds.get().w - 2.0 * edit.pad_x.get();
    assert_eq!(caret.x, inner);
}

/// The theme's padding left and right of a field's text.
fn pad() -> f32 {
    let (edit, _) = field("x");
    edit.pad_x.get()
}

/// A multiline field `inner` pixels wide inside, focused and painted.
fn wrapped(text: &str, inner: f32) -> TextEdit {
    let signal = Signal::new(String::from(text));
    let mut edit = TextEdit::new(&signal)
        .multiline(true)
        .width(inner + 2.0 * pad());
    send(&mut edit, &Event::Focus);
    paint_node(&mut edit, &LIGHT_THEME);
    edit
}

fn line_ranges(edit: &TextEdit) -> Vec<core::ops::Range<usize>> {
    let view = edit.view.borrow();
    view.layout.lines.iter().map(|l| l.range.clone()).collect()
}

const CTRL: Modifiers = Modifiers::new(false, true, false, false);

#[test]
fn arrows_move_from_a_word_end_where_a_wrapped_line_hangs_its_space() {
    // Line 1 is "abcd efgh " (its space hangs past the edge), then Hebrew.
    let font = crate::font_context::FontContext::default();
    let mut edit = wrapped("abcd efgh שלוםשלום", font.measure("abcd efgh") + 4.0);
    assert_eq!(line_ranges(&edit)[0], 0..10);
    edit.editor
        .borrow_mut()
        .move_to("abcd efgh שלוםשלום", 5, false);
    assert_eq!(press(&mut edit, KeyCode::Right, CTRL), 9, "word end");
    assert_eq!(press(&mut edit, KeyCode::Left, Modifiers::NONE), 8);
    assert_eq!(press(&mut edit, KeyCode::Right, Modifiers::NONE), 9);
    // Past the line's right end: on to the next line's start.
    assert_eq!(press(&mut edit, KeyCode::Right, Modifiers::NONE), 10);
}

#[test]
fn arrows_cross_wrapped_right_to_left_lines_at_their_left_ends() {
    let font = crate::font_context::FontContext::default();
    let mut edit = wrapped("שלום עולם שלום", font.measure("שלום") + 4.0);
    assert_eq!(line_ranges(&edit), [0..9, 9..18, 18..26]);
    press(&mut edit, KeyCode::Home, CTRL);
    let mut walk = Vec::new();
    for _ in 0..5 {
        walk.push(press(&mut edit, KeyCode::Left, Modifiers::NONE));
    }
    // Leftward through the first line, then to the second line's start (its
    // right end).
    assert_eq!(walk, [2, 4, 6, 8, 9]);
    let view_row = |edit: &TextEdit, at: usize| edit.view.borrow().locate(at).0;
    assert_eq!(view_row(&edit, 9), 1);
    // Rightward from there: back to the first line's end.
    assert_eq!(press(&mut edit, KeyCode::Right, Modifiers::NONE), 8);
    assert_eq!(view_row(&edit, 8), 0);
}

#[test]
fn a_right_to_left_composition_is_underlined_whole_and_its_caret_at_its_end() {
    let (mut edit, _) = field("");
    send(
        &mut edit,
        &Event::ImePreedit {
            text: String::from("שלום"),
            cursor: Some((8, 8)),
        },
    );
    paint_node(&mut edit, &LIGHT_THEME);
    let view = edit.view.borrow();
    let line = &view.layout.lines[0];
    assert!(line.run.is_rtl());
    let left = view.line_x[0];
    // The underline spans the whole composition, not one pixel.
    assert_eq!(view.composition_spans(), [(0, left, left + line.run.width)]);
    // The caret after the composition's last letter: at its left end.
    let o = edit.origin();
    assert_eq!(edit.caret_area.get().map(|r| r.x), Some(o.x + left));
}

#[test]
fn right_reaches_the_end_of_text_ending_in_hebrew() {
    // "abc " (0..4), then שלום (4..12) ending the line against its direction.
    let (mut edit, _) = field("abc שלום");
    press(&mut edit, KeyCode::Home, Modifiers::NONE);
    let mut walk = vec![0];
    for _ in 0..8 {
        walk.push(press(&mut edit, KeyCode::Right, Modifiers::NONE));
    }
    assert_eq!(walk, [0, 1, 2, 3, 4, 10, 8, 6, 12]);
    // The end sits at the right edge, past the word.
    let view = edit.view.borrow();
    assert_eq!(view.caret(12).x, view.layout.lines[0].run.width);
}
