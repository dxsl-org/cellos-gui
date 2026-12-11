// SPDX-License-Identifier: MIT OR Apache-2.0
use super::*;

fn px(b: &Bitmap, x: usize, y: usize) -> [u8; 4] {
    let at = (y * b.width() as usize + x) * 4;
    b.pixels()[at..at + 4].try_into().unwrap()
}

#[test]
fn png_pixels_arrive_as_straight_bgra() {
    let b = Bitmap::decode(include_bytes!("test_assets/rgba-2x2.png")).unwrap();
    assert_eq!((b.width(), b.height()), (2, 2));
    assert_eq!(px(&b, 0, 0), [0, 0, 255, 255]);
    assert_eq!(px(&b, 1, 0), [0, 255, 0, 128]);
    assert_eq!(px(&b, 0, 1), [255, 0, 0, 255]);
    assert_eq!(px(&b, 1, 1), [255, 255, 255, 0]);
    let gray = Bitmap::decode(include_bytes!("test_assets/gray-3x1.png")).unwrap();
    assert_eq!(px(&gray, 1, 0), [128, 128, 128, 255]);
    let deep = Bitmap::decode(include_bytes!("test_assets/rgb16-1x1.png")).unwrap();
    assert_eq!(px(&deep, 0, 0), [0x9a, 0x56, 0x12, 255]);
}

#[test]
fn baseline_and_progressive_jpegs_decode() {
    let near = |a: [u8; 4], b: [u8; 4]| a.iter().zip(b).all(|(x, y)| x.abs_diff(y) <= 4);
    let base = Bitmap::decode(include_bytes!("test_assets/solid-16.jpg")).unwrap();
    assert!(
        near(px(&base, 7, 7), [0xcc, 0x66, 0x33, 255]),
        "{:?}",
        px(&base, 7, 7)
    );
    let prog = Bitmap::decode(include_bytes!("test_assets/progressive-16.jpg")).unwrap();
    assert!(
        near(px(&prog, 3, 12), [0x33, 0x66, 0xcc, 255]),
        "{:?}",
        px(&prog, 3, 12)
    );
}

#[test]
fn huge_truncated_and_foreign_bytes_are_errors() {
    let huge = include_bytes!("test_assets/huge-header.png");
    assert_eq!(Bitmap::decode(huge).err(), Some(DecodeError::TooLarge));
    let png = include_bytes!("test_assets/rgba-2x2.png");
    for cut in [8, 20, 33, 40, png.len() - 13] {
        assert!(Bitmap::decode(&png[..cut]).is_err(), "cut at {cut}");
    }
    let jpg = include_bytes!("test_assets/solid-16.jpg");
    for cut in [2, 20, jpg.len() / 2] {
        assert!(Bitmap::decode(&jpg[..cut]).is_err(), "cut at {cut}");
    }
    assert_eq!(
        Bitmap::decode(b"GIF89a").err(),
        Some(DecodeError::Unsupported)
    );
    assert_eq!(Bitmap::decode(b"").err(), Some(DecodeError::Unsupported));
}
