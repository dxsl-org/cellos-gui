// SPDX-License-Identifier: MIT OR Apache-2.0
use super::*;

fn at(text: &str, cursor: usize) -> (String, Editor) {
    let editor = Editor {
        cursor,
        anchor: cursor,
        ..Editor::default()
    };
    (String::from(text), editor)
}

#[test]
fn characters_keep_their_combining_marks_together() {
    let (text, mut e) = at("e\u{0302}\u{0301}x", 0);
    e.motion(&text, Motion::Right, false);
    assert_eq!(e.cursor, "e\u{0302}\u{0301}".len());
    e.motion(&text, Motion::Left, false);
    assert_eq!(e.cursor, 0);
    let (mut text, mut e) = at("aế", "aế".len());
    e.delete_back(&mut text, false);
    assert_eq!(text, "a");
}

#[test]
fn words_lines_and_ends() {
    let text = "one two_2, three\nfour";
    let (_, mut e) = at(text, 0);
    e.motion(text, Motion::WordRight, false);
    assert_eq!(&text[..e.cursor], "one");
    e.motion(text, Motion::WordRight, false);
    assert_eq!(&text[..e.cursor], "one two_2");
    e.motion(text, Motion::WordLeft, false);
    assert_eq!(&text[e.cursor..e.cursor + 5], "two_2");
    e.motion(text, Motion::LineEnd, false);
    assert_eq!(&text[..e.cursor], "one two_2, three");
    e.motion(text, Motion::End, false);
    e.motion(text, Motion::LineStart, false);
    assert_eq!(&text[e.cursor..], "four");
    e.motion(text, Motion::Start, false);
    assert_eq!(e.cursor, 0);
}

#[test]
fn shift_movement_selects_and_plain_movement_collapses() {
    let (mut text, mut e) = at("hello world", 0);
    e.motion(&text, Motion::WordRight, true);
    assert_eq!(e.selected(&text), "hello");
    e.motion(&text, Motion::Left, false);
    assert!(
        !e.has_selection() && e.cursor == 0,
        "left collapses to the start"
    );
    e.select_all(&text);
    assert!(e.insert(&mut text, "X", true));
    assert_eq!(text, "X");
    e.select_word_at("say hello, now", 6);
    assert_eq!(e.selected("say hello, now"), "hello");
}

#[test]
fn typing_is_one_undo_step_per_word_and_redo_restores() {
    let (mut text, mut e) = at("", 0);
    for c in ["h", "i", " ", "y", "o"] {
        e.insert(&mut text, c, true);
    }
    assert_eq!(text, "hi yo");
    assert!(e.undo(&mut text));
    assert_eq!(text, "hi ");
    assert!(e.undo(&mut text));
    assert_eq!(text, "");
    assert!(!e.undo(&mut text));
    assert!(e.redo(&mut text));
    assert!(e.redo(&mut text));
    assert_eq!((text.as_str(), e.cursor), ("hi yo", 5));
    e.delete_back(&mut text, true);
    assert_eq!(text, "hi ");
    e.undo(&mut text);
    assert_eq!(text, "hi yo");
}

#[test]
fn history_is_bounded() {
    let (mut text, mut e) = at("", 0);
    for _ in 0..UNDO_LIMIT + 20 {
        e.insert(&mut text, "a", false);
    }
    let mut undone = 0;
    while e.undo(&mut text) {
        undone += 1;
    }
    assert_eq!(undone, UNDO_LIMIT);
    assert_eq!(text.len(), 20);
}

#[test]
fn the_character_limit_cuts_insertions() {
    let (mut text, mut e) = at("abc", 3);
    e.max_chars = Some(5);
    e.insert(&mut text, "ếfgh", false);
    assert_eq!(text, "abcếf");
    assert!(!e.insert(&mut text, "z", true), "full");
    e.select_all(&text);
    e.insert(&mut text, "1234567", false);
    assert_eq!(text, "12345", "a replaced selection frees its room");
}

#[test]
fn a_caret_outside_changed_text_is_snapped() {
    let (_, mut e) = at("aế", 3);
    e.clamp("a");
    assert_eq!(e.cursor, 1);
    e.clamp("");
    assert_eq!((e.cursor, e.anchor), (0, 0));
}
