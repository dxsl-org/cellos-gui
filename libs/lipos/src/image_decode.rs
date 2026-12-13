// SPDX-License-Identifier: MIT OR Apache-2.0
//! [`Bitmap::decode`]: PNG and JPEG bytes to a bitmap (feature
//! `image-decode`; WebP with `image-webp`, GIF with `image-gif`). The bytes are untrusted: the size in the header is
//! checked before any pixel buffer is allocated, and broken files are an
//! error, never a panic.

extern crate alloc;
use alloc::vec::Vec;

use zune_core::{bytestream::ZCursor, colorspace::ColorSpace, options::DecoderOptions};

use crate::render::Bitmap;

#[cfg(any(feature = "image-webp", feature = "image-gif"))]
#[path = "image_formats.rs"]
mod formats;

/// The widest and tallest image decoded.
pub(crate) const MAX_SIDE: usize = 16_384;
/// The most bytes a decoded image may take (BGRA).
pub(crate) const MAX_BYTES: usize = 256 << 20;

/// Why bytes are no bitmap.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DecodeError {
    /// Not PNG or JPEG, nor WebP or GIF with their features.
    Unsupported,
    /// Wider or taller than 16384 pixels, or over 256 MiB decoded.
    TooLarge,
    /// An image file that does not decode.
    Corrupt,
}

impl core::fmt::Display for DecodeError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(match self {
            Self::Unsupported => "not an image format this build decodes",
            Self::TooLarge => "the image is too large",
            Self::Corrupt => "the image is damaged",
        })
    }
}

/// `width × height` pixels, if within the limits.
fn checked(width: usize, height: usize) -> Result<usize, DecodeError> {
    let count = width.checked_mul(height).ok_or(DecodeError::TooLarge)?;
    if width == 0 || height == 0 {
        return Err(DecodeError::Corrupt);
    }
    let fits = width <= MAX_SIDE && height <= MAX_SIDE && count <= MAX_BYTES / 4;
    fits.then_some(count).ok_or(DecodeError::TooLarge)
}

impl Bitmap {
    /// Decode PNG (any bit depth, with or without alpha) or JPEG
    /// (baseline or progressive) bytes; with feature `image-webp` WebP
    /// (lossy, lossless, alpha; an animation's first frame), with
    /// `image-gif` a GIF's first frame.
    ///
    /// # Errors
    /// [`DecodeError::Unsupported`] for other formats, `TooLarge` past the
    /// limits (checked from the header, before decoding), `Corrupt` for a
    /// broken or truncated file.
    pub fn decode(bytes: &[u8]) -> Result<Bitmap, DecodeError> {
        // The limits are checked here, after the header, so a large image is
        // `TooLarge` rather than a decoder error.
        let options = DecoderOptions::new_safe()
            .set_max_width(usize::MAX)
            .set_max_height(usize::MAX)
            .png_set_strip_to_8bit(true);
        let (width, height, count, pixels, space) = if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
            let mut d = zune_png::PngDecoder::new_with_options(ZCursor::new(bytes), options);
            d.decode_headers().map_err(|_| DecodeError::Corrupt)?;
            let (w, h) = d.dimensions().ok_or(DecodeError::Corrupt)?;
            let count = checked(w, h)?;
            let space = d.colorspace().ok_or(DecodeError::Corrupt)?;
            let pixels = d.decode_raw().map_err(|_| DecodeError::Corrupt)?;
            (w, h, count, pixels, space)
        } else if bytes.starts_with(b"\xff\xd8") {
            let options = options.jpeg_set_out_colorspace(ColorSpace::RGBA);
            let mut d = zune_jpeg::JpegDecoder::new_with_options(ZCursor::new(bytes), options);
            d.decode_headers().map_err(|_| DecodeError::Corrupt)?;
            let (w, h) = d.dimensions().ok_or(DecodeError::Corrupt)?;
            let count = checked(w, h)?;
            let pixels = d.decode().map_err(|_| DecodeError::Corrupt)?;
            (w, h, count, pixels, ColorSpace::RGBA)
        } else {
            #[cfg(feature = "image-webp")]
            if formats::is_webp(bytes) {
                return finish(formats::webp(bytes)?);
            }
            #[cfg(feature = "image-gif")]
            if formats::is_gif(bytes) {
                return finish(formats::gif(bytes)?);
            }
            return Err(DecodeError::Unsupported);
        };
        let pixels = to_bgra(count, pixels, space)?;
        Bitmap::from_bgra(width as u32, height as u32, pixels).ok_or(DecodeError::Corrupt)
    }
}

impl Bitmap {
    /// Decode `bytes` (any format [`decode`](Self::decode) takes) into
    /// `texture`, as its next version. A JPEG the texture's size is decoded
    /// straight into its pixels (no image-sized allocation: a camera or
    /// screencast stream); otherwise the decoded image replaces them (the
    /// texture takes the new size).
    ///
    /// # Errors
    /// As [`decode`](Self::decode). A JPEG that breaks halfway leaves the
    /// texture partly overwritten.
    pub fn decode_into(bytes: &[u8], texture: &crate::render::Texture) -> Result<(), DecodeError> {
        if bytes.starts_with(b"\xff\xd8") {
            let options = DecoderOptions::new_safe()
                .set_max_width(usize::MAX)
                .set_max_height(usize::MAX)
                .jpeg_set_out_colorspace(ColorSpace::RGBA);
            let mut d = zune_jpeg::JpegDecoder::new_with_options(ZCursor::new(bytes), options);
            d.decode_headers().map_err(|_| DecodeError::Corrupt)?;
            let (w, h) = d.dimensions().ok_or(DecodeError::Corrupt)?;
            checked(w, h)?;
            if texture.size() == (w as u32, h as u32) {
                let mut result = Ok(());
                texture.update(|dst| {
                    result = d.decode_into(dst).map_err(|_| DecodeError::Corrupt);
                    for px in dst.as_chunks_mut::<4>().0 {
                        px.swap(0, 2);
                    }
                });
                return result;
            }
        }
        let bitmap = Self::decode(bytes)?;
        let (w, h) = (bitmap.width(), bitmap.height());
        if texture.size() == (w, h) {
            texture.update(|dst| dst.copy_from_slice(bitmap.pixels()));
        } else {
            texture.resize_with(w, h, bitmap.into_pixels());
        }
        Ok(())
    }
}

/// The bitmap of WebP/GIF pixels.
#[cfg(any(feature = "image-webp", feature = "image-gif"))]
fn finish((w, h, count, pixels, alpha): formats::Decoded) -> Result<Bitmap, DecodeError> {
    let space = if alpha {
        ColorSpace::RGBA
    } else {
        ColorSpace::RGB
    };
    let pixels = to_bgra(count, pixels, space)?;
    Bitmap::from_bgra(w as u32, h as u32, pixels).ok_or(DecodeError::Corrupt)
}

/// `pixels` of `space` as BGRA, expanded in place (never two full images).
fn to_bgra(count: usize, mut pixels: Vec<u8>, space: ColorSpace) -> Result<Vec<u8>, DecodeError> {
    let channels = match space {
        ColorSpace::RGBA => 4,
        ColorSpace::RGB => 3,
        ColorSpace::LumaA => 2,
        ColorSpace::Luma => 1,
        _ => return Err(DecodeError::Unsupported),
    };
    if pixels.len() != count * channels {
        return Err(DecodeError::Corrupt);
    }
    pixels.resize(count * 4, 0);
    for i in (0..count).rev() {
        let s = i * channels;
        let (r, g, b, a) = match channels {
            4 => (pixels[s], pixels[s + 1], pixels[s + 2], pixels[s + 3]),
            3 => (pixels[s], pixels[s + 1], pixels[s + 2], 255),
            2 => (pixels[s], pixels[s], pixels[s], pixels[s + 1]),
            _ => (pixels[s], pixels[s], pixels[s], 255),
        };
        pixels[i * 4..i * 4 + 4].copy_from_slice(&[b, g, r, a]);
    }
    Ok(pixels)
}

/// What `image_url("..")` in `.lipos` compiles to: the file's bitmap, or
/// none when it does not decode.
#[doc(hidden)]
pub fn image_file(bytes: &[u8]) -> Option<Bitmap> {
    Bitmap::decode(bytes).ok()
}

#[cfg(test)]
#[path = "image_decode_tests.rs"]
mod tests;
