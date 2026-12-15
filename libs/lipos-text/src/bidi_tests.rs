// SPDX-License-Identifier: MPL-2.0
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
use super::*;
use crate::fonts::{FontId, Fonts};
use crate::layout::LayoutOptions;
use alloc::rc::Rc;
use alloc::vec;

/// Hebrew letters are two bytes each in UTF-8.
const SHALOM: &str = "שלום";

fn runs(text: &str, base: u8) -> Vec<(Range<usize>, u8)> {
    let mut out = Vec::new();
    level_runs(text, base, &mut out);
    out
}

fn order(levels: &[u8]) -> Vec<usize> {
    let mut out = Vec::new();
    visual_order(levels, &mut out);
    out
}

/// The glyph clusters of `text` shaped as a line, left to right.
fn clusters(fonts: &Fonts, text: &str, direction: TextDirection) -> Vec<u32> {
    let run = fonts.shape_directed(text, FontId::UI, 16.0, 0.0, direction);
    run.glyphs.iter().map(|g| g.cluster).collect()
}

#[test]
fn only_right_to_left_text_and_controls_need_the_algorithm() {
    for text in ["", "Hello, world 123", "Tiếng Việt", "😀 emoji", "Ω ∑ →"] {
        assert!(!needs_bidi(text), "{text}");
    }
    for text in [
        SHALOM,
        "مرحبا",
        "٣",
        "a\u{200F}b",
        "a\u{202E}b",
        "a\u{2067}b",
    ] {
        assert!(needs_bidi(text), "{text}");
    }
}

#[test]
fn the_first_strong_character_sets_the_paragraph_direction() {
    let auto = TextDirection::Auto;
    assert_eq!(auto.base_level("Hello שלום"), 0);
    assert_eq!(auto.base_level("שלום Hello"), 1);
    assert_eq!(auto.base_level("123 مرحبا"), 1);
    assert_eq!(auto.base_level("123 ..."), 0);
    assert_eq!(auto.base_level(""), 0);
    assert_eq!(TextDirection::RightToLeft.base_level("Hello"), 1);
    assert_eq!(TextDirection::LeftToRight.base_level(SHALOM), 0);
}

#[test]
fn level_runs_split_where_the_direction_changes() {
    // Spaces between the two directions take the paragraph's.
    assert_eq!(
        runs("Hello שלום world 123", 0),
        vec![(0..6, 0), (6..14, 1), (14..24, 0)]
    );
    // Latin and digits inside right-to-left text sit one level up.
    assert_eq!(runs("שלום world", 1), vec![(0..9, 1), (9..14, 2)]);
    assert_eq!(runs("عدد 42", 1), vec![(0..7, 1), (7..9, 2)]);
    // L1: trailing spaces fall back to the paragraph level.
    assert_eq!(
        runs("abc שלום ", 0),
        vec![(0..4, 0), (4..12, 1), (12..13, 0)]
    );
    assert!(runs("", 1).is_empty());
}

#[test]
fn a_cluster_with_marks_is_never_split_across_levels() {
    // Hebrew letter with a point (U+05B8), Arabic letter with a fatha.
    for text in ["אָב", "بَت"] {
        assert_eq!(runs(text, 0), vec![(0..text.len(), 1)]);
    }
}

#[test]
fn visual_order_reverses_from_the_highest_level_down() {
    assert_eq!(order(&[0, 1, 0]), [0, 1, 2]);
    assert_eq!(order(&[1, 2, 1]), [2, 1, 0]);
    assert_eq!(order(&[0, 1, 2, 1, 0]), [0, 3, 2, 1, 4]);
    assert_eq!(order(&[1, 1, 2, 2, 1]), [4, 2, 3, 1, 0]);
    assert_eq!(order(&[0, 0]), [0, 1]);
    assert!(order(&[]).is_empty());
}

#[test]
fn a_mixed_line_shows_its_hebrew_right_to_left() {
    let fonts = Fonts::new();
    // "abc " then שלום (bytes 4..12) then " def".
    assert_eq!(
        clusters(&fonts, "abc שלום def", TextDirection::Auto),
        [0, 1, 2, 3, 10, 8, 6, 4, 12, 13, 14, 15]
    );
    // In a right-to-left paragraph the Latin word keeps its own order.
    assert_eq!(
        clusters(&fonts, "שלום abc", TextDirection::Auto),
        [9, 10, 11, 8, 6, 4, 2, 0]
    );
    let run = fonts.shape_cached("שלום abc", FontId::UI, 16.0, 0.0);
    assert!(run.is_rtl());
    let x: Vec<f32> = run.glyphs.iter().map(|g| g.x).collect();
    assert!(x.windows(2).all(|w| w[0] < w[1]), "pen goes right: {x:?}");
}

#[test]
fn left_to_right_text_takes_the_fast_path_unchanged() {
    let fonts = Fonts::new();
    for text in ["Hello, world", "Tiếng Việt có dấu", "AVATAR fi"] {
        let run = fonts.shape(text, FontId::UI, 16.0);
        assert_eq!(run.level, 0);
        assert!(run.bidi_runs.is_empty() && !run.is_bidi());
        let plain = fonts.shape_uniform(text, FontId::UI, 16.0, 0.0, false);
        assert_eq!(run.glyphs, plain.glyphs);
        assert_eq!(run.width, plain.width);
    }
}

#[test]
fn right_to_left_shaping_mirrors_brackets() {
    let fonts = Fonts::new();
    let glyph = |text: &str, rtl: bool| {
        fonts.shape_uniform(text, FontId::UI, 16.0, 0.0, rtl).glyphs[0].glyph
    };
    assert_ne!(glyph("(", false), glyph(")", false));
    assert_eq!(glyph("(", true), glyph(")", false));
    assert_eq!(glyph("[", true), glyph("]", false));
}

#[test]
fn wrapped_lines_keep_the_paragraph_direction_and_reorder_alone() {
    let fonts = Fonts::new();
    let text = "שלום עולם abc def";
    let one_line = fonts.layout(text, &LayoutOptions::new(FontId::UI, 16.0));
    let first = fonts.measure("שלום עולם", FontId::UI, 16.0);
    let options = LayoutOptions {
        max_width: first + 1.0,
        wrap: true,
        ..LayoutOptions::new(FontId::UI, 16.0)
    };
    let layout = fonts.layout(text, &options);
    assert_eq!(one_line.lines.len(), 1);
    let ranges: Vec<_> = layout.lines.iter().map(|l| l.range.clone()).collect();
    assert_eq!(ranges, [0..18, 18..25]);
    for line in &layout.lines {
        assert!(line.run.is_rtl(), "every line starts at the right");
        assert!(line.run.width <= options.max_width);
    }
    let cluster = |i: usize| -> Vec<u32> {
        layout.lines[i]
            .run
            .glyphs
            .iter()
            .map(|g| g.cluster)
            .collect()
    };
    // Line 1: two Hebrew words right to left (the hanging space dropped).
    assert_eq!(cluster(0), [15, 13, 11, 9, 8, 6, 4, 2, 0]);
    // Line 2 is all Latin, still left to right inside its right-to-left line.
    assert_eq!(cluster(1), [0, 1, 2, 3, 4, 5, 6]);
    assert_eq!(layout.lines[1].run.bidi_runs.len(), 1);
}

#[test]
fn every_right_to_left_or_control_character_is_in_the_scanned_blocks() {
    use BidiClass::*;
    let missed: Vec<char> = (0..=0x10_FFFF)
        .filter_map(char::from_u32)
        .filter(|&c| {
            let class = unicode_bidi::bidi_class(c);
            matches!(
                class,
                R | AL | AN | LRE | LRO | RLE | RLO | PDF | LRI | RLI | FSI | PDI
            ) && !is_bidi_trigger(c)
        })
        .collect();
    assert!(missed.is_empty(), "{missed:?}");
}

#[test]
fn font_runs_inside_right_to_left_text_are_placed_right_to_left() {
    let mut fonts = Fonts::new();
    // A box-drawing line: in the monospace face, not in the UI face.
    fonts.add_fallback(FontId::MONO);
    let run = fonts.shape_uniform("א─ב─", FontId::UI, 16.0, 0.0, true);
    let order: Vec<(u32, FontId)> = run.glyphs.iter().map(|g| (g.cluster, g.font)).collect();
    assert_eq!(
        order,
        [
            (7, FontId::MONO),
            (5, FontId::UI),
            (2, FontId::MONO),
            (0, FontId::UI)
        ]
    );
    let x: Vec<f32> = run.glyphs.iter().map(|g| g.x).collect();
    assert_eq!(x[0], 0.0);
    assert!(x.windows(2).all(|w| w[0] < w[1]), "{x:?}");
    let last = run.glyphs.len() - 1;
    let ends = fonts.measure("א", FontId::UI, 16.0);
    assert!((run.width - ends - x[last]).abs() < 0.01);
}

#[test]
fn wrapped_lines_take_their_levels_from_the_whole_paragraph() {
    // Digits after Arabic are Arabic numbers (W2) even on the next line, so
    // "123 456" there reads right to left as a block: "456 123".
    let fonts = Fonts::new();
    let text = "abc مرحبا 123 456";
    let options = LayoutOptions {
        max_width: fonts.measure("abc مرحبا", FontId::UI, 16.0) + 1.0,
        wrap: true,
        ..LayoutOptions::new(FontId::UI, 16.0)
    };
    let layout = fonts.layout(text, &options);
    let ranges: Vec<_> = layout.lines.iter().map(|l| l.range.clone()).collect();
    assert_eq!(ranges, [0..15, 15..22]);
    let second: Vec<u32> = layout.lines[1]
        .run
        .glyphs
        .iter()
        .map(|g| g.cluster)
        .collect();
    assert_eq!(second, [4, 5, 6, 3, 0, 1, 2]);
    assert!(!layout.lines[1].run.is_rtl());
    // Alone, the same text is one left-to-right run.
    let alone = fonts.shape("123 456", FontId::UI, 16.0);
    assert!(alone.bidi_runs.is_empty() && !alone.is_bidi());
}

#[test]
fn one_direction_text_is_shaped_and_cached_once() {
    let fonts = Fonts::new();
    for (text, rtl) in [("שלום", true), ("hello", false), ("٣", false)] {
        let measured = fonts.shape_cached(text, FontId::UI, 16.0, 0.0);
        let uniform = fonts.shape_uniform(text, FontId::UI, 16.0, 0.0, rtl);
        assert!(Rc::ptr_eq(&measured, &uniform), "{text}");
        assert!(measured.bidi_runs.is_empty(), "{text}");
    }
}
