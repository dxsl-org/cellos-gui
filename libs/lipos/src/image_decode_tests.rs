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
    let gif = if cfg!(feature = "image-gif") {
        DecodeError::Corrupt
    } else {
        DecodeError::Unsupported
    };
    assert_eq!(Bitmap::decode(b"GIF89a").err(), Some(gif));
    assert_eq!(Bitmap::decode(b"").err(), Some(DecodeError::Unsupported));
}

#[cfg(feature = "image-webp")]
mod webp {
    use super::*;

    #[test]
    fn decodes_webp_lossy() {
        let b = Bitmap::decode(include_bytes!("test_assets/tiny.webp")).unwrap();
        assert_eq!((b.width(), b.height()), (8, 6));
        let near = px(&b, 4, 3)
            .iter()
            .zip([0xe0, 0x80, 0x20, 255])
            .all(|(a, b)| a.abs_diff(b) <= 6);
        assert!(near, "{:?}", px(&b, 4, 3));
    }

    #[test]
    fn decodes_webp_alpha_straight() {
        let b = Bitmap::decode(include_bytes!("test_assets/tiny_alpha.webp")).unwrap();
        assert_eq!((b.width(), b.height()), (4, 4));
        assert_eq!(px(&b, 0, 0), [0, 0, 255, 255]);
        assert_eq!(
            px(&b, 1, 1),
            [0, 255, 0, 128],
            "straight alpha, not premultiplied"
        );
        assert_eq!(px(&b, 2, 3)[3], 0);
    }

    #[test]
    fn oversized_webp_is_too_large() {
        let mut bytes = include_bytes!("test_assets/tiny_alpha.webp").to_vec();
        // VP8L header after the signature byte: 14-bit width-1, 14-bit height-1.
        let at = bytes.windows(4).position(|w| w == b"VP8L").unwrap() + 9;
        let bits: u32 = 16_383 | (16_383 << 14) | (1 << 28);
        bytes[at..at + 4].copy_from_slice(&bits.to_le_bytes());
        assert_eq!(Bitmap::decode(&bytes).err(), Some(DecodeError::TooLarge));
    }

    #[test]
    fn webp_frames_larger_than_the_canvas_are_refused() {
        // A VP8L bitstream claiming 16384² inside a 4 × 4 canvas.
        let mut file = alloc::vec::Vec::from(&b"RIFF\0\0\0\0WEBPVP8L\x05\0\0\0\x2f"[..]);
        let bits: u32 = 16_383 | (16_383 << 14);
        file.extend_from_slice(&bits.to_le_bytes());
        assert!(super::super::formats::frames_exceed(&file, 4, 4));
        assert!(!super::super::formats::frames_exceed(&file, 16_384, 16_384));
        let real = include_bytes!("test_assets/tiny_alpha.webp");
        assert!(!super::super::formats::frames_exceed(real, 4, 4));
    }

    #[test]
    fn truncated_webp_errors() {
        for file in [
            &include_bytes!("test_assets/tiny.webp")[..],
            include_bytes!("test_assets/tiny_alpha.webp"),
        ] {
            for cut in [12, 20, file.len() - 4] {
                assert!(Bitmap::decode(&file[..cut]).is_err(), "cut at {cut}");
            }
        }
    }
}

#[cfg(feature = "image-gif")]
mod gif {
    use super::*;

    #[test]
    fn decodes_gif_first_frame() {
        let b = Bitmap::decode(include_bytes!("test_assets/tiny.gif")).unwrap();
        assert_eq!((b.width(), b.height()), (6, 5));
        assert_eq!(px(&b, 0, 0), [0, 0, 255, 255], "red, the first frame");
        assert_eq!(px(&b, 5, 4)[3], 0, "the transparent index");
    }

    #[test]
    fn gif_frame_off_the_screen_is_transparent() {
        let mut bytes = include_bytes!("test_assets/tiny.gif").to_vec();
        // The first image descriptor: 0x2c, then left (u16 LE).
        let at = bytes.iter().position(|b| *b == 0x2c).unwrap() + 1;
        bytes[at..at + 2].copy_from_slice(&100u16.to_le_bytes());
        let b = Bitmap::decode(&bytes).unwrap();
        assert!(b.pixels().iter().all(|v| *v == 0));
    }

    #[test]
    fn gif_huge_logical_screen_rejected() {
        let mut bytes = include_bytes!("test_assets/tiny.gif").to_vec();
        bytes[6..10].copy_from_slice(&[0xff, 0xff, 0xff, 0xff]);
        assert_eq!(Bitmap::decode(&bytes).err(), Some(DecodeError::TooLarge));
        let file = include_bytes!("test_assets/tiny.gif");
        for cut in [6, 13, file.len() / 2] {
            assert!(Bitmap::decode(&file[..cut]).is_err(), "cut at {cut}");
        }
    }
}
