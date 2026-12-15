// SPDX-License-Identifier: MPL-2.0
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
use super::*;
use crate::bidi::TextDirection;
use crate::fonts::{FontId, Fonts};
use crate::run::ShapedGlyph;
use alloc::rc::Rc;
use alloc::vec;

/// "abc " (0..4), שלום (4..12, right to left), " def" (12..16).
const MIXED_LTR: &str = "abc שלום def";
/// שלום (0..8), " abc " (8..13, abc left to right), עולם (13..21).
const MIXED_RTL: &str = "שלום abc עולם";
/// The bundled fonts draw every Hebrew letter as the same missing-glyph
/// box; punctuation inside the right-to-left word gives its clusters
/// different advances.
const UNEVEN: &str = "ab ש-ל!!ו,ם cd";

fn shaped(text: &str) -> Rc<TextRun> {
    Fonts::new().shape_directed(text, FontId::UI, 16.0, 0.0, TextDirection::Auto)
}

fn stops(run: &TextRun, len: usize) -> Vec<(usize, f32)> {
    let mut out = Vec::new();
    run.boundaries(len, &mut out);
    out
}

fn x_of(stops: &[(usize, f32)], at: usize) -> f32 {
    stops.iter().find(|s| s.0 == at).unwrap().1
}

#[test]
fn every_offset_of_mixed_text_round_trips_through_its_caret_x() {
    use TextDirection::{Auto, LeftToRight, RightToLeft};
    let fonts = Fonts::new();
    for (text, direction) in [
        (MIXED_LTR, Auto),
        (MIXED_RTL, Auto),
        (UNEVEN, Auto),
        ("Hello world", Auto),
        ("שלום עולם", Auto),
        // Ending, or starting, against the paragraph's direction.
        ("abc שלום", Auto),
        ("שלום עולם 123", Auto),
        ("שלום abc", LeftToRight),
        ("abc שלום", RightToLeft),
    ] {
        let run = fonts.shape_directed(text, FontId::UI, 16.0, 0.0, direction);
        let stops = stops(&run, text.len());
        let offsets: Vec<usize> = stops.iter().map(|s| s.0).collect();
        let expected: Vec<usize> = text
            .char_indices()
            .map(|(i, _)| i)
            .chain([text.len()])
            .collect();
        assert_eq!(offsets, expected, "{text}: logical order");
        // Both outer edges of the line are caret positions.
        assert!(stops.iter().any(|s| s.1 == 0.0), "{text}: left edge");
        assert!(stops.iter().any(|s| s.1 == run.width), "{text}: right edge");
        for &(at, x) in &stops {
            assert!((0.0..=run.width).contains(&x), "{text}: {at} at {x}");
            assert_eq!(run.hit(x, text.len()), at, "{text}: x {x}");
        }
    }
}

#[test]
fn the_caret_follows_the_paragraph_direction_at_a_direction_change() {
    let run = shaped(MIXED_LTR);
    let x = |at: usize| {
        stops(&run, MIXED_LTR.len())
            .iter()
            .find(|s| s.0 == at)
            .unwrap()
            .1
    };
    let hebrew = &run.bidi_runs[1];
    assert_eq!((hebrew.range.clone(), hebrew.level), (4..12, 1));
    // After the space (left to right, like the paragraph): its right edge,
    // the Hebrew word's left edge.
    assert_eq!(x(4), hebrew.x);
    // After the Hebrew word: the next character's leading edge, the word's right.
    assert_eq!(x(12), hebrew.x + hebrew.width);
    // Inside the word, offsets go right to left.
    assert!(x(6) > x(8) && x(8) > x(10) && x(10) > x(4));
    let rtl = shaped("שלום");
    assert_eq!(stops(&rtl, 8).first(), Some(&(0, rtl.width)));
    assert_eq!(stops(&rtl, 8).last(), Some(&(8, 0.0)));
}

#[test]
fn clicks_past_the_ends_go_to_the_text_ends() {
    for (text, start_x, end_x) in [("Hello", -5.0, 500.0), ("שלום", 500.0, -5.0)] {
        let run = shaped(text);
        assert_eq!(run.hit(start_x, text.len()), 0, "{text}");
        assert_eq!(run.hit(end_x, text.len()), text.len(), "{text}");
    }
}

#[test]
fn a_selection_across_a_direction_change_is_two_boxes() {
    let run = shaped(MIXED_LTR);
    let len = MIXED_LTR.len();
    let mut spans = Vec::new();
    // "c " and the first two Hebrew letters (the right end of the word).
    run.selection(2..8, len, &mut spans);
    let at = |at: usize| stops(&run, len).iter().find(|s| s.0 == at).unwrap().1;
    assert_eq!(spans.len(), 2, "{spans:?}");
    assert_eq!(spans[0], (at(2), at(4)));
    assert_eq!(spans[1].0, at(8));
    assert_eq!(spans[1].1, at(12));
    // A range in one direction is one box.
    run.selection(0..len, len, &mut spans);
    assert_eq!(spans, vec![(0.0, run.width)]);
    run.selection(4..12, len, &mut spans);
    assert_eq!(spans.len(), 1);
    run.selection(3..3, len, &mut spans);
    assert!(spans.is_empty());
}

#[test]
fn arrow_keys_walk_the_caret_stops_left_to_right_on_screen() {
    let run = shaped(MIXED_LTR);
    let stops = stops(&run, MIXED_LTR.len());
    let walk_from = |at: usize, right: bool| {
        let mut walk = vec![at];
        while let Some(next) = visual_neighbor(&stops, x_of(&stops, *walk.last().unwrap()), right) {
            walk.push(next);
        }
        walk
    };
    let walk = walk_from(0, true);
    assert_eq!(walk, [0, 1, 2, 3, 4, 10, 8, 6, 12, 13, 14, 15, 16]);
    let mut back = walk_from(16, false);
    back.reverse();
    assert_eq!(back, walk);
}

#[test]
fn uneven_clusters_walk_and_select_by_their_own_widths() {
    let run = shaped(UNEVEN);
    let len = UNEVEN.len();
    let stops = stops(&run, len);
    let mut walk = vec![0];
    while let Some(next) = visual_neighbor(&stops, x_of(&stops, *walk.last().unwrap()), true) {
        walk.push(next);
    }
    // "ab " (0..3), then the word (3..15) right to left: past ם (13..15),
    // "," (12), ו (10..12), "!" (9), "!" (8), ל (6..8), "-" (5), ש (3..5),
    // then " cd".
    assert_eq!(walk, [0, 1, 2, 3, 13, 12, 10, 9, 8, 6, 5, 15, 16, 17, 18]);
    let widths: Vec<f32> = walk
        .windows(2)
        .map(|w| x_of(&stops, w[1]) - x_of(&stops, w[0]))
        .collect();
    assert!(
        widths.iter().any(|&w| (w - widths[4]).abs() > 1.0),
        "{widths:?}"
    );
    // "-ל!" (5..9): the box between the stops of 9 and 5.
    let mut spans = Vec::new();
    run.selection(5..9, len, &mut spans);
    assert_eq!(spans, [(x_of(&stops, 9), x_of(&stops, 5))]);
}

#[test]
fn a_ligature_over_several_characters_is_one_box() {
    // "אבג" right to left, with א and ב (0..4) drawn as one glyph.
    let glyph = |cluster: u32, x: f32| ShapedGlyph {
        glyph: 1,
        font: FontId::UI,
        x,
        y: 0.0,
        cluster,
        color: false,
    };
    let run = TextRun {
        glyphs: vec![glyph(4, 0.0), glyph(0, 10.0)],
        width: 20.0,
        level: 1,
        len: 6,
        ..TextRun::default()
    };
    let stops = stops(&run, 6);
    assert_eq!(stops, [(0, 20.0), (4, 10.0), (6, 0.0)]);
    // A caret inside the ligature (offset 2) sits at its start's x; arrows
    // step from there.
    assert_eq!(visual_neighbor(&stops, 20.0, false), Some(4));
    assert_eq!(visual_neighbor(&stops, 20.0, true), None);
    let mut spans = Vec::new();
    run.selection(0..2, 6, &mut spans);
    assert_eq!(spans, [(10.0, 20.0)]);
    assert_eq!(run.hit(18.0, 6), 0);
    assert_eq!(run.hit(12.0, 6), 4);
}

#[test]
fn spaces_past_a_wrapped_lines_end_follow_the_shaped_text() {
    // A wrapped line "foo " shows "foo": its word end is a stop too.
    let fonts = Fonts::new();
    let ltr = fonts.shape("foo", FontId::UI, 16.0);
    let ends: Vec<_> = stops(&ltr, 4).into_iter().skip(3).collect();
    assert_eq!(ends, [(3, ltr.width), (4, ltr.width)]);
    let rtl = fonts.shape("שלום", FontId::UI, 16.0);
    let ends: Vec<_> = stops(&rtl, 9).into_iter().skip(4).collect();
    assert_eq!(ends, [(8, 0.0), (9, 0.0)]);
}

#[test]
fn logical_advances_measure_what_comes_before_each_offset() {
    let fonts = Fonts::new();
    let run = shaped(MIXED_RTL);
    let mut advances = Vec::new();
    run.advances(MIXED_RTL.len(), &mut advances);
    assert_eq!(advances.first(), Some(&(0, 0.0)));
    assert_eq!(advances.last().unwrap().0, MIXED_RTL.len());
    assert!((advances.last().unwrap().1 - run.width).abs() < 0.01);
    assert!(advances.windows(2).all(|w| w[0].1 <= w[1].1));
    let hebrew = fonts.measure("שלום", FontId::UI, 16.0);
    let after = advances.iter().find(|a| a.0 == 8).unwrap().1;
    assert!((after - hebrew).abs() < 0.01, "{after} vs {hebrew}");
}
