// SPDX-License-Identifier: MIT OR Apache-2.0
use super::*;
use crate::event::{Event, KeyCode, Modifiers, MouseButton};
use crate::font_context::FontContext;
use crate::node::send;
use crate::prelude::*;
use crate::testing::Harness;
use crate::theme::{Theme, DARK_THEME, LIGHT_THEME};
use crate::widgets::style::test_support::{fills, lines, paint_node, strokes, text_color};

fn key(key: KeyCode, m: Modifiers) -> Event {
    Event::KeyPress { key, modifiers: m }
}
const NONE: Modifiers = Modifiers::NONE;
const SHIFT: Modifiers = Modifiers::new(true, false, false, false);
const CTRL: Modifiers = Modifiers::new(false, true, false, false);
const CTRL_SHIFT: Modifiers = Modifiers::new(true, true, false, false);

fn laid_out(edit: &mut TextEdit, size: Size) {
    let mut font = FontContext::default();
    edit.layout(
        Constraints::root(size),
        &mut crate::layout::LayoutCx::new(&mut font),
    );
}

#[test]
fn typing_after_the_text_was_replaced_in_the_same_tick_does_not_panic() {
    let text = Signal::new(String::from("héllo"));
    let mut edit = TextEdit::new(text.clone());
    send(&mut edit, &Event::Focus);
    send(&mut edit, &key(KeyCode::End, NONE));
    // A "Clear" button runs earlier in the same event batch.
    text.set(String::new());
    send(&mut edit, &Event::Char('x'));
    assert_eq!(&*text.get(), "x");
    // A caret left inside a multi-byte char snaps back to its start.
    text.set(String::from("é"));
    edit.editor.borrow_mut().cursor = 1;
    send(&mut edit, &key(KeyCode::Backspace, NONE));
    send(&mut edit, &key(KeyCode::Delete, NONE));
    assert_eq!(&*text.get(), "");
}

#[test]
fn field_text_placeholder_and_focus_use_theme_tokens() {
    for theme in [&LIGHT_THEME as &dyn Theme, &DARK_THEME] {
        let mut edit = TextEdit::new(Signal::new(String::new())).placeholder("Search");
        let buf = paint_node(&mut edit, theme);
        assert_eq!(fills(&buf)[0].1, theme.input_bg());
        assert_eq!(strokes(&buf), [theme.border()]);
        assert_eq!(text_color(&buf, "Search"), Some(theme.text_secondary()));

        let mut edit = TextEdit::new(Signal::new(String::from("cellos")));
        send(&mut edit, &Event::Focus);
        let buf = paint_node(&mut edit, theme);
        assert_eq!(fills(&buf)[0].1, theme.input_focused_bg());
        assert_eq!(strokes(&buf), [theme.input_focused_border()]);
        assert_eq!(text_color(&buf, "cellos"), Some(theme.text_primary()));
        assert_eq!(lines(&buf), [theme.text_primary()], "the caret");
    }
}

#[test]
fn clicking_proportional_text_places_the_caret_at_the_measured_boundary() {
    let text = Signal::new(String::from("Wiii"));
    let mut edit = TextEdit::new(text.clone());
    laid_out(&mut edit, Size::new(200.0, 80.0));
    send(&mut edit, &Event::Focus); // `App` focuses before the press
    let x = PADDING + FontContext::default().measure("W");
    let button = MouseButton::Left;
    send(
        &mut edit,
        &Event::MousePress {
            pos: Point::new(x, 6.0),
            button,
        },
    );
    assert_eq!(edit.editor.borrow().cursor, 1);
    send(&mut edit, &Event::Char('x'));
    assert_eq!(&*text.get(), "Wxiii");
}

#[test]
fn vietnamese_navigation_and_deletion_keep_combining_sequences_whole() {
    let text = Signal::new(String::from("e\u{0302}\u{0301}W"));
    let mut edit = TextEdit::new(text.clone());
    send(&mut edit, &Event::Focus);
    edit.editor.borrow_mut().cursor = "e\u{0302}\u{0301}".len();
    send(&mut edit, &key(KeyCode::Backspace, NONE));
    assert_eq!(&*text.get(), "W");
    assert_eq!(edit.editor.borrow().cursor, 0);
}

#[test]
fn selection_clipboard_and_undo_through_the_app() {
    let text = Signal::new(String::from("hello world"));
    let other = Signal::new(String::new());
    let edited = Rc::new(Cell::new(0));
    let count = edited.clone();
    let root = lipos_column(
        TextEdit::new(&text).on_edited(move |_| count.set(count.get() + 1)),
        TextEdit::new(&other),
    );
    let mut ui = Harness::new(root, (240, 120));
    ui.click(10.0, 10.0);
    ui.press_with(KeyCode::Home, NONE);
    ui.press_with(KeyCode::Right, CTRL_SHIFT);
    ui.press_with(KeyCode::Char('c'), CTRL);
    ui.press_with(KeyCode::Char('x'), CTRL);
    assert_eq!(&*text.get(), " world");
    ui.press_with(KeyCode::End, NONE);
    ui.press_with(KeyCode::Char('v'), CTRL);
    assert_eq!(&*text.get(), " worldhello");
    ui.press_with(KeyCode::Char('z'), CTRL);
    assert_eq!(&*text.get(), " world");
    ui.press_with(KeyCode::Char('z'), CTRL_SHIFT);
    assert_eq!(&*text.get(), " worldhello");
    assert_eq!(edited.get(), 4, "cut, paste, undo, redo");
    // The clipboard is the app's: the second field pastes it too.
    ui.click(10.0, 45.0);
    ui.press_with(KeyCode::Char('v'), CTRL);
    assert_eq!(&*other.get(), "hello");
    ui.press_with(KeyCode::Left, SHIFT);
    ui.type_text("O");
    assert_eq!(&*other.get(), "hellO");
}

fn lipos_column(a: TextEdit, b: TextEdit) -> FlexBox {
    FlexBox::column().gap(8.0).child(a).child(b)
}

#[test]
fn multiline_fields_break_lines_and_move_between_them() {
    let text = Signal::new(String::from("first"));
    let submitted = Rc::new(Cell::new(false));
    let done = submitted.clone();
    let edit = TextEdit::new(&text)
        .multiline(true)
        .on_submitted(move |_| done.set(true));
    let mut ui = Harness::new(edit, (240, 200));
    ui.click(100.0, 10.0);
    ui.press(KeyCode::End);
    ui.press(KeyCode::Enter);
    ui.type_text("second");
    assert_eq!(&*text.get(), "first\nsecond");
    assert!(!submitted.get());
    ui.press(KeyCode::Up);
    ui.press(KeyCode::Home);
    ui.type_text(">");
    assert_eq!(&*text.get(), ">first\nsecond");
    ui.press_with(KeyCode::Enter, CTRL);
    assert!(submitted.get());
}

#[test]
fn password_read_only_and_max_length() {
    let secret = Signal::new(String::from("pw"));
    let mut ui = Harness::new(
        TextEdit::new(&secret).password(true).max_length(4),
        (200, 60),
    );
    ui.click(10.0, 10.0);
    ui.press(KeyCode::End);
    ui.type_text("xyz!");
    assert_eq!(&*secret.get(), "pwxy");
    ui.press_with(KeyCode::Char('a'), CTRL);
    ui.press_with(KeyCode::Char('c'), CTRL);
    assert_eq!(
        ui.app().platform_clipboard(),
        None,
        "a password is never copied"
    );

    let fixed = Signal::new(String::from("fixed"));
    let mut ui = Harness::new(TextEdit::new(&fixed).read_only(true), (200, 60));
    ui.click(10.0, 10.0);
    ui.type_text("x");
    ui.press(KeyCode::Backspace);
    assert_eq!(&*fixed.get(), "fixed");
}

#[test]
fn the_input_method_composes_in_place_and_commits() {
    let text = Signal::new(String::from("ab"));
    let mut ui = Harness::new(TextEdit::new(&text), (200, 60));
    ui.click(10.0, 10.0);
    ui.press(KeyCode::End);
    let plain = ui.frame();
    ui.send(&[Event::ImePreedit {
        text: String::from("ni"),
        cursor: Some((2, 2)),
    }]);
    assert_eq!(&*text.get(), "ab", "a composition is not text yet");
    assert!(ui.frame() != plain, "but it is shown");
    let area = ui.app().text_area().expect("the caret is reported");
    ui.send(&[Event::ImeCommit(String::from("你"))]);
    assert_eq!(&*text.get(), "ab你");
    assert!(area.x > 10.0);
}

#[test]
fn a_double_click_selects_a_word() {
    let text = Signal::new(String::from("one two three"));
    let mut ui = Harness::new(TextEdit::new(&text), (240, 60));
    let x = PADDING + FontContext::default().measure("one tw");
    ui.click(x, 10.0);
    ui.click(x, 10.0);
    ui.type_text("2");
    assert_eq!(&*text.get(), "one 2 three");
}

#[test]
fn a_focus_handle_moves_the_focus() {
    let (a, b) = (Signal::new(String::new()), Signal::new(String::new()));
    let second = FocusHandle::new();
    let root = lipos_column(TextEdit::new(&a), TextEdit::new(&b).focus_handle(&second));
    let mut ui = Harness::new(root, (240, 120));
    ui.click(10.0, 10.0);
    second.focus();
    ui.type_text("x");
    assert_eq!((a.get().as_str(), b.get().as_str()), ("", "x"));
}
