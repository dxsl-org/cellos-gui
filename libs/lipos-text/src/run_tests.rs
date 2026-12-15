// SPDX-License-Identifier: MPL-2.0
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
use super::*;
use crate::fonts::Fonts;
use alloc::string::String;
use alloc::vec;
use unicode_normalization::UnicodeNormalization;

const VIETNAMESE: &str = "ăâđêôơưáàảãạắằẳẵặấầẩẫậéèẻẽẹếềểễệíìỉĩịóòỏõọốồổỗộớờởỡợúùủũụứừửữựýỳỷỹỵĂÂĐÊÔƠƯÁÀẢÃẠẮẰẲẴẶẤẦẨẪẬÉÈẺẼẸẾỀỂỄỆÍÌỈĨỊÓÒỎÕỌỐỒỔỖỘỚỜỞỠỢÚÙỦŨỤỨỪỬỮỰÝỲỶỸỴ";

const BUNDLED: [FontId; 6] = [
    FontId::UI,
    FontId::UI_SEMIBOLD,
    FontId::UI_ITALIC,
    FontId::UI_SEMIBOLD_ITALIC,
    FontId::MONO,
    FontId::MONO_BOLD,
];

#[test]
fn bundled_faces_cover_vietnamese_and_keep_terminal_fixed_pitch() {
    let fonts = Fonts::new();
    for font in BUNDLED {
        let run = fonts.shape(VIETNAMESE, font, 16.0);
        assert!(
            run.glyphs.iter().all(|g| g.glyph != 0 && g.font == font),
            "{font:?}"
        );
        if font == FontId::MONO || font == FontId::MONO_BOLD {
            let advance = fonts.measure("M", font, 16.0);
            for c in ["i", "W", " ", "0", "ế", "Đ"] {
                assert_eq!(fonts.measure(c, font, 16.0), advance, "{font:?}: {c}");
            }
        } else {
            assert!(fonts.measure("WWWW", font, 16.0) > fonts.measure("iiii", font, 16.0));
        }
    }
}

#[test]
fn decomposed_vietnamese_shapes_measures_and_paints_identically() {
    let fonts = Fonts::new();
    let text = "Tiếng Việt: ắ ậ ễ ỡ ự Đ";
    let decomposed: String = text.nfd().collect();
    let (a, b) = (
        fonts.shape(text, FontId::UI, 18.0),
        fonts.shape(&decomposed, FontId::UI, 18.0),
    );
    assert_eq!(a.width, b.width);
    assert_eq!(a.width, fonts.measure(text, FontId::UI, 18.0));
    let glyphs = |r: &TextRun| r.glyphs.iter().map(|g| (g.glyph, g.x)).collect::<Vec<_>>();
    assert_eq!(glyphs(&a), glyphs(&b));
    let mut composed_pixels = vec![255; 420 * 48 * 4];
    let mut decomposed_pixels = composed_pixels.clone();
    for (pixels, run) in [(&mut composed_pixels, &a), (&mut decomposed_pixels, &b)] {
        let size = (420, 48, 420 * 4);
        fonts.draw_run(
            pixels,
            size,
            (4.0, 4.0),
            run,
            [30, 60, 90, 255],
            (0, 0, 420, 48),
        );
    }
    assert_eq!(composed_pixels, decomposed_pixels);
    let (composed_px, _) = composed_pixels.as_chunks::<4>();
    assert!(composed_px.iter().any(|p| p[0] > 30 && p[0] < 255));
    assert!(composed_px.iter().all(|p| p[3] == 255));
}

#[test]
fn clusters_keep_combining_marks_with_their_base() {
    let fonts = Fonts::new();
    let text = "e\u{0302}\u{0301} Wi";
    let run = fonts.shape(text, FontId::UI, 16.0);
    assert_eq!(run.glyphs.len(), 4, "ế, space, W, i");
    assert_eq!(run.glyphs[0].cluster, 0);
    assert_eq!(run.glyphs[1].cluster as usize, "e\u{0302}\u{0301}".len());
    let mut bounds = Vec::new();
    run.boundaries(text.len(), &mut bounds);
    assert_eq!(bounds.len(), 5);
    assert_eq!(bounds[1], ("e\u{0302}\u{0301}".len(), run.glyphs[1].x));
    assert_eq!(*bounds.last().unwrap(), (text.len(), run.width));
}

#[test]
fn a_missing_character_comes_from_the_first_fallback_that_has_it() {
    let mut fonts = Fonts::new();
    // Inter has no box-drawing glyphs; JetBrains Mono does.
    let run = fonts.shape("a│", FontId::UI, 16.0);
    assert_eq!(run.glyphs[1].glyph, 0, "no fallback: the missing glyph");
    let mono = fonts
        .register_static("terminal", lipos_fonts::JETBRAINS_MONO_REGULAR)
        .unwrap();
    assert_eq!(fonts.by_name("terminal"), Some(mono));
    fonts.add_fallback(mono);
    let run = fonts.shape("a│", FontId::UI, 16.0);
    assert_eq!((run.glyphs[0].font, run.glyphs[1].font), (FontId::UI, mono));
    assert_ne!(run.glyphs[1].glyph, 0);
    assert!(fonts.register("broken", &[1, 2, 3]).is_none());
}

#[test]
fn clipping_preserves_outside_pixels_and_stride_padding() {
    let fonts = Fonts::new();
    let (width, height) = (48, 32);
    let stride = width * 4 + 12;
    let mut pixels = vec![37; stride * height];
    let before = pixels.clone();
    let run = fonts.shape("Tiếng Việt", FontId::UI_ITALIC, 24.0);
    let size = (width as u32, height as u32, stride);
    fonts.draw_run(
        &mut pixels,
        size,
        (-9.0, -3.0),
        &run,
        [20, 100, 220, 180],
        (5, 6, 35, 25),
    );
    for y in 0..height {
        for x in 0..width {
            if !(5..35).contains(&x) || !(6..25).contains(&y) {
                let offset = y * stride + x * 4;
                assert_eq!(&pixels[offset..offset + 4], &before[offset..offset + 4]);
            }
        }
        assert_eq!(
            &pixels[y * stride + width * 4..(y + 1) * stride],
            &before[y * stride + width * 4..(y + 1) * stride]
        );
    }
    assert!(pixels[6 * stride + 5 * 4..25 * stride]
        .iter()
        .zip(&before[6 * stride + 5 * 4..25 * stride])
        .any(|(a, b)| a != b));
}

#[test]
fn advances_and_kerning_add_up_to_the_measured_width() {
    let fonts = Fonts::new();
    let text = "AVATAR Wave To";
    let mut sum = 0.0;
    let mut prev = None;
    for c in text.chars() {
        if let Some(p) = prev {
            sum += fonts.kerning(FontId::UI, p, c, 20.0);
        }
        sum += fonts.advance(FontId::UI, c, 20.0);
        prev = Some(c);
    }
    assert!(
        (sum - fonts.measure(text, FontId::UI, 20.0)).abs() < 0.01,
        "{sum}"
    );
}

#[test]
fn a_face_subset_draws_its_faces_and_the_first_one_for_the_rest() {
    let all = Fonts::new();
    let some = Fonts::with_faces(&[
        (FontId::UI_SEMIBOLD, lipos_fonts::INTER_SEMIBOLD),
        (FontId::MONO, lipos_fonts::JETBRAINS_MONO_REGULAR),
    ])
    .unwrap();
    let width = |fonts: &Fonts, font| fonts.measure("Files", font, 13.0);
    assert_eq!(width(&some, FontId::MONO), width(&all, FontId::MONO));
    let semibold = width(&all, FontId::UI_SEMIBOLD);
    assert_eq!(width(&some, FontId::UI_SEMIBOLD), semibold);
    assert_eq!(
        width(&some, FontId::UI),
        semibold,
        "absent ids draw the first face"
    );
    assert_eq!(width(&some, FontId(99)), semibold, "so do unknown ids");
    assert_eq!(some.by_name("ui"), None);
    assert_eq!(some.by_name("mono"), Some(FontId::MONO));
    assert!(Fonts::with_faces(&[]).is_none());
    assert!(Fonts::with_faces(&[(FontId(6), lipos_fonts::INTER_REGULAR)]).is_none());
    assert!(Fonts::with_faces(&[(FontId::UI, b"not a font")]).is_none());
}

#[test]
fn opentype_features_substitute_and_kern() {
    let fonts = Fonts::new();
    // JetBrains Mono's contextual alternates join "->"; Inter kerns "AV" (GPOS only).
    let arrow = fonts.shape("->", FontId::MONO, 20.0);
    let hyphen = fonts.shape("-", FontId::MONO, 20.0).glyphs[0].glyph;
    assert_ne!(arrow.glyphs[0].glyph, hyphen, "calt substituted the arrow");
    let av = fonts.measure("AV", FontId::UI, 20.0);
    let apart = fonts.advance(FontId::UI, 'A', 20.0) + fonts.advance(FontId::UI, 'V', 20.0);
    assert!(av < apart - 0.5, "{av} vs {apart}");
}

#[test]
fn a_combining_mark_without_a_precomposed_form_sits_on_its_base() {
    let fonts = Fonts::new();
    // q + dot below has no precomposed character: GPOS places the mark.
    let run = fonts.shape("q\u{0323}", FontId::UI, 20.0);
    let q = fonts.advance(FontId::UI, 'q', 20.0);
    let [base, mark] = run.glyphs[..] else {
        panic!("two glyphs: {:?}", run.glyphs);
    };
    assert_eq!((base.cluster, mark.cluster), (0, 0), "one grapheme");
    assert!(
        mark.x < q && mark.y > 0.0,
        "below q, not after it: {mark:?}"
    );
    assert_eq!(run.width, q);
}

#[test]
fn shaping_the_same_text_again_comes_from_the_cache() {
    let fonts = Fonts::new();
    let first = fonts.shape_cached("Tiếng Việt", FontId::UI, 16.0, 0.0);
    let misses = fonts.runs.borrow().misses;
    let again = fonts.shape_cached("Tiếng Việt", FontId::UI, 16.0, 0.0);
    assert!(alloc::rc::Rc::ptr_eq(&first, &again));
    assert_eq!(fonts.runs.borrow().misses, misses);
    assert_eq!(fonts.measure("Tiếng Việt", FontId::UI, 16.0), first.width);
    // Another size is another run.
    assert_ne!(
        fonts
            .shape_cached("Tiếng Việt", FontId::UI, 17.0, 0.0)
            .width,
        first.width
    );
}
