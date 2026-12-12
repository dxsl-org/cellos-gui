// SPDX-License-Identifier: MPL-2.0
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
//! Anti-aliased fills, strokes and lines.

use super::{Canvas, Radii, RoundRect, OPAQUE};

const W: u32 = 40;
const WHITE: [u8; 4] = [255, 255, 255, 255];

/// Draw white on an opaque black buffer; the result's blue channel is the
/// coverage, 0–255.
fn draw(f: impl FnOnce(&mut Canvas<'_>)) -> Vec<u8> {
    let mut px = vec![0u8; (W * W * 4) as usize];
    for p in px.chunks_mut(4) {
        p[3] = 255;
    }
    f(&mut Canvas::new(&mut px, W, W, W as usize * 4));
    px.chunks(4).map(|p| p[0]).collect()
}

#[test]
fn square_corners_fill_exactly_like_the_crisp_fill() {
    let shape = RoundRect::new(3, 4, 20, 11, Radii::default());
    let smooth = draw(|c| c.fill_round_smooth(&shape, Some(WHITE), |_, _| WHITE));
    assert_eq!(smooth, draw(|c| c.fill_round(&shape, WHITE)));
}

#[test]
fn a_corner_covers_a_quarter_disc() {
    for r in [3u32, 8, 15] {
        let shape = RoundRect::new(0, 0, 2 * r + 4, 2 * r + 4, Radii::all(r));
        let covered: u32 = (0..r)
            .flat_map(|row| (0..r).map(move |col| (col, row)))
            .map(|(col, row)| shape.coverage(col, row))
            .sum();
        let area = covered as f32 / OPAQUE as f32;
        let disc = core::f32::consts::PI * (r * r) as f32 / 4.0;
        assert!((area - disc).abs() < disc * 0.02, "r={r}: {area} vs {disc}");
        assert_eq!(shape.coverage(0, 0), 0, "the outer corner pixel is empty");
        assert_eq!(shape.coverage(r, r), OPAQUE);
        assert_eq!(shape.coverage(2 * r + 4, 0), 0, "outside the shape");
    }
}

#[test]
fn a_stroke_and_the_inset_fill_add_up_to_the_whole_fill() {
    let shape = RoundRect::new(2, 2, 30, 24, Radii::all(9));
    let inner = shape.inset(3).unwrap();
    let band = draw(|c| c.stroke_round_smooth(&shape, 3, Some(WHITE), |_, _| WHITE));
    let hole = draw(|c| c.fill_round_smooth(&inner, Some(WHITE), |_, _| WHITE));
    let whole = draw(|c| c.fill_round_smooth(&shape, Some(WHITE), |_, _| WHITE));
    for i in 0..whole.len() {
        let sum = u32::from(band[i]) + u32::from(hole[i]);
        assert!(
            sum.abs_diff(u32::from(whole[i])) <= 2,
            "pixel {i}: {sum} vs {}",
            whole[i]
        );
    }
    let stroke = band;
    let at = |x: u32, y: u32| stroke[(y * W + x) as usize];
    assert_eq!(at(17, 2), 255, "straight sides are solid");
    assert_eq!(at(17, 5), 0, "the band is three pixels wide");
    assert_eq!(at(17, 14), 0, "hollow");
}

#[test]
fn axis_aligned_and_diagonal_lines_match_the_crisp_line() {
    for (a, b) in [((2, 5), (30, 5)), ((7, 1), (7, 33)), ((3, 3), (20, 20))] {
        let smooth = draw(|c| c.line_smooth(a.0 as f32, a.1 as f32, b.0 as f32, b.1 as f32, WHITE));
        assert_eq!(
            smooth,
            draw(|c| c.line(a.0, a.1, b.0, b.1, WHITE)),
            "{a:?}→{b:?}"
        );
    }
}

#[test]
fn a_slanted_line_splits_each_step_between_two_pixels() {
    let px = draw(|c| c.line_smooth(1.0, 2.0, 31.0, 9.0, WHITE));
    for x in 1..=31u32 {
        let column: u32 = (0..W).map(|y| u32::from(px[(y * W + x) as usize])).sum();
        assert!(column.abs_diff(255) <= 2, "column {x}: {column}");
    }
    assert!(px.iter().any(|&v| v > 0 && v < 255), "partial pixels");
}

#[test]
fn far_off_and_non_finite_lines_are_cheap_or_skipped() {
    let far = draw(|c| c.line_smooth(-1e9, 5.0, 1e9, 6.0, WHITE));
    assert!(far.iter().any(|&v| v > 0));
    let nan = draw(|c| c.line_smooth(f32::NAN, 0.0, 5.0, 5.0, WHITE));
    assert!(nan.iter().all(|&v| v == 0));
}

#[test]
fn a_wide_line_covers_its_width_with_round_ends() {
    let px = draw(|c| c.line_wide(5.0, 10.0, 30.0, 10.0, 2.0, WHITE));
    let column = |x: u32| -> u32 { (0..W).map(|y| u32::from(px[(y * W + x) as usize])).sum() };
    for x in 8..28 {
        assert!(
            column(x).abs_diff(2 * 255) <= 4,
            "column {x}: {}",
            column(x)
        );
    }
    assert!(column(4) > 0 && column(4) < column(8), "the end rounds off");
    assert_eq!(column(3), 0, "nothing before the cap");
    assert_eq!(column(33), 0, "nothing past the end and its cap");
    let dot = draw(|c| c.line_wide(10.0, 10.0, 10.0, 10.0, 3.0, WHITE));
    assert_eq!(
        dot[(10 * W + 10) as usize],
        255,
        "a zero-length line is a dot"
    );
    let nan = draw(|c| c.line_wide(f32::NAN, 0.0, 5.0, 5.0, 2.0, WHITE));
    assert!(nan.iter().all(|&v| v == 0));
}
