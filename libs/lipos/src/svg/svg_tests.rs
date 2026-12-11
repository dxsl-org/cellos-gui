// SPDX-License-Identifier: MIT OR Apache-2.0
use super::*;

/// `src` drawn at `w × h`; `px(x, y)` is BGRA.
struct Drawn {
    w: usize,
    pixels: Vec<u8>,
}

impl Drawn {
    fn px(&self, x: usize, y: usize) -> [u8; 4] {
        let at = (y * self.w + x) * 4;
        self.pixels[at..at + 4].try_into().unwrap()
    }
}

fn draw(src: &str, w: u32, h: u32) -> Drawn {
    Drawn {
        w: w as usize,
        pixels: render(&parse(src), w, h, None),
    }
}

const RED: [u8; 4] = [0, 0, 255, 255];
const CLEAR: [u8; 4] = [0, 0, 0, 0];

#[test]
fn shapes_fill_inside_and_leave_outside_clear() {
    let d = draw(
        r#"<svg viewBox="0 0 20 20"><rect x="5" y="5" width="10" height="10" fill="red"/></svg>"#,
        20,
        20,
    );
    assert_eq!(d.px(10, 10), RED);
    assert_eq!(d.px(2, 2), CLEAR);
    assert_eq!(d.px(17, 10), CLEAR);
    let c = draw(
        r##"<svg viewBox="0 0 20 20"><circle cx="10" cy="10" r="8" fill="#00f"/></svg>"##,
        20,
        20,
    );
    assert_eq!(c.px(10, 10), [255, 0, 0, 255]);
    assert_eq!(c.px(1, 1), CLEAR);
}

#[test]
fn the_view_box_scales_and_centres() {
    // A 10×10 view in a 40×20 box: scaled ×2, centred with 10 px each side.
    let d = draw(
        r#"<svg viewBox="0 0 10 10"><rect x="5" width="5" height="10" fill="red"/></svg>"#,
        40,
        20,
    );
    assert_eq!(d.px(25, 10), RED);
    assert_eq!(d.px(15, 10), CLEAR);
    assert_eq!(d.px(35, 10), CLEAR);
}

#[test]
fn an_inner_contour_wound_the_other_way_is_a_hole() {
    let d = draw(
        r#"<svg viewBox="0 0 10 10"><path d="M0 0H10V10H0Z M3 3V7H7V3Z" fill="red"/></svg>"#,
        10,
        10,
    );
    assert_eq!(d.px(1, 1), RED);
    assert_eq!(d.px(5, 5), CLEAR);
}

#[test]
fn strokes_cover_their_width_around_the_line() {
    let src = r#"<svg viewBox="0 0 20 20"><path d="M2 10 L18 10" stroke="red" stroke-width="4" fill="none"/></svg>"#;
    let d = draw(src, 20, 20);
    assert_eq!(d.px(10, 9), RED);
    assert_eq!(d.px(10, 4), CLEAR);
    // A polyline bending back on itself still covers the bend.
    let bent = r#"<svg viewBox="0 0 20 20"><polyline points="2,2 18,10 2,18" stroke="red" stroke-width="3" fill="none"/></svg>"#;
    assert_eq!(draw(bent, 20, 20).px(17, 10), RED);
}

#[test]
fn arcs_transforms_and_groups() {
    let arcs = r#"<svg viewBox="0 0 20 20"><path d="M2 10 A8 8 0 1 0 18 10 A8 8 0 1 0 2 10Z" fill="red"/></svg>"#;
    let d = draw(arcs, 20, 20);
    assert_eq!((d.px(10, 10), d.px(10, 4), d.px(1, 1)), (RED, RED, CLEAR));
    let moved = r#"<svg viewBox="0 0 20 20"><g fill="red" transform="translate(10 0)"><rect width="5" height="5"/></g></svg>"#;
    let d = draw(moved, 20, 20);
    assert_eq!((d.px(12, 2), d.px(2, 2)), (RED, CLEAR));
}

#[test]
fn opacity_and_tint_change_only_what_they_should() {
    let src = r#"<svg viewBox="0 0 4 4"><rect width="4" height="4" fill="red" fill-opacity="0.5"/></svg>"#;
    let half = draw(src, 4, 4).px(2, 2);
    assert_eq!(half[..3], [0, 0, 255]);
    assert!(half[3].abs_diff(128) <= 1, "{half:?}");
    let tinted = render(&parse(src), 4, 4, Some([0, 255, 0]));
    assert_eq!(tinted[40..43], [0, 255, 0]);
    assert!(tinted[43].abs_diff(128) <= 1);
}

#[test]
fn shapes_past_the_right_edge_stay_in_their_rows() {
    let d = draw(
        r#"<svg viewBox="0 0 20 20"><rect x="15" y="0" width="30" height="20" fill="red"/></svg>"#,
        20,
        20,
    );
    assert_eq!(d.px(19, 5), RED);
    assert_eq!(d.px(0, 6), CLEAR);
}

#[test]
fn unsupported_parts_are_named_and_skipped() {
    let doc = parse(
        r#"<svg viewBox="0 0 10 10"><defs><linearGradient id="g"/></defs>
        <text x="1">hi</text><rect width="5" height="5" fill="url(#g)"/></svg>"#,
    );
    // Definitions count only where used: the gradient shows as the paint.
    for what in ["text", "gradient or pattern paint"] {
        assert!(doc.skipped.iter().any(|s| s == what), "{:?}", doc.skipped);
    }
}

#[test]
fn broken_documents_never_panic() {
    let src = r##"<svg width="12" height="12" viewBox="0 0 12 12"><g transform="rotate(30 6 6)"><path d="M1 1 C 2 3, 4 5, 6 7 S 9 9 10 2 Q 5 5 2 2 T 4 4 A 3 2 10 0 1 8 8 Z" stroke="#123" fill="blue"/></g></svg>"##;
    for cut in 0..src.len() {
        if src.is_char_boundary(cut) {
            let _ = render(&parse(&src[..cut]), 12, 12, None);
        }
    }
    let doc = parse(src);
    assert_eq!(doc.size, (12.0, 12.0));
}
