// SPDX-License-Identifier: MIT OR Apache-2.0
//! Frames as PNG files, through zune-png's encoder (the `image-decode`
//! feature's dependency).

use alloc::vec::Vec;

use zune_core::bit_depth::BitDepth;
use zune_core::colorspace::ColorSpace;
use zune_core::options::EncoderOptions;
use zune_png::PngEncoder;

/// A PNG file (RGBA, 8 bits per channel) of a `width` × `height` frame in the
/// layout [`Harness::frame`](super::Harness::frame) returns: BGRA bytes, row
/// after row, no padding.
///
/// # Panics
///
/// When `bgra` is not `width * height * 4` bytes long.
pub fn png(bgra: &[u8], width: u32, height: u32) -> Vec<u8> {
    let (w, h) = (width as usize, height as usize);
    assert_eq!(bgra.len(), w * h * 4, "frame is not {width}×{height} BGRA");
    let rgba: Vec<u8> = bgra
        .as_chunks::<4>()
        .0
        .iter()
        .flat_map(|&[b, g, r, a]| [r, g, b, a])
        .collect();
    let options = EncoderOptions::new(w, h, ColorSpace::RGBA, BitDepth::Eight);
    let mut out = Vec::new();
    PngEncoder::new(&rgba, options)
        .encode(&mut out)
        .expect("a sized RGBA buffer always encodes into a Vec");
    out
}
