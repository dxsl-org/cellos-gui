// SPDX-License-Identifier: MIT OR Apache-2.0
use alloc::string::String;

use super::*;
use crate::event::Modifiers;
use crate::prelude::*;

const CTRL: Modifiers = Modifiers::new(false, true, false, false);

/// What Ctrl+C copies from the focused field.
fn copied(ui: &mut Harness) -> Option<String> {
    ui.press_with(KeyCode::Char('c'), CTRL);
    ui.app().platform_clipboard()
}

#[test]
fn diff_reports_the_bounding_box_and_count() {
    let a = alloc::vec![0u8; 8 * 6 * 4];
    let mut b = a.clone();
    assert_eq!(diff(&a, &b, 8), None);
    for (x, y) in [(3, 4), (5, 1)] {
        b[(y * 8 + x) * 4 + 1] = 9;
    }
    let (rect, count) = diff(&a, &b, 8).unwrap();
    assert_eq!((rect.x, rect.y, rect.w, rect.h, count), (3, 1, 3, 4, 2));
}

#[test]
fn dragging_across_a_field_selects_its_text() {
    let text = Signal::new(String::from("hello world"));
    let mut ui = Harness::new(TextEdit::new(&text), (240, 40));
    ui.drag((1.0, 15.0), (239.0, 15.0), 4);
    assert_eq!(copied(&mut ui).as_deref(), Some("hello world"));
}

#[test]
fn double_click_selects_a_word() {
    let text = Signal::new(String::from("hello world"));
    let mut ui = Harness::new(TextEdit::new(&text), (240, 40));
    ui.double_click(14.0, 15.0);
    assert_eq!(copied(&mut ui).as_deref(), Some("hello"));
}

#[cfg(feature = "image-decode")]
mod png {
    use super::*;
    use zune_core::bytestream::ZCursor;
    use zune_png::PngDecoder;

    fn ui() -> Harness {
        Harness::with_scale(
            FlexBox::column()
                .child(Text::new("PNG"))
                .child(Button::new("ok")),
            (100, 50),
            2.0,
        )
    }

    #[test]
    fn png_decodes_to_the_frame() {
        let mut ui = ui();
        let frame = ui.frame();
        let mut decoder = PngDecoder::new(ZCursor::new(ui.frame_png()));
        let rgba = decoder.decode_raw().unwrap();
        let bgra: Vec<u8> = rgba
            .as_chunks::<4>()
            .0
            .iter()
            .flat_map(|&[r, g, b, a]| [b, g, r, a])
            .collect();
        assert_eq!(bgra, frame);
    }

    #[test]
    fn png_has_the_physical_size() {
        let png = ui().frame_png();
        let be = |i: usize| u32::from_be_bytes(png[i..i + 4].try_into().unwrap());
        assert_eq!(&png[12..16], b"IHDR");
        assert_eq!((be(16), be(20)), (100, 50));
    }
}
