// SPDX-License-Identifier: MIT OR Apache-2.0
//! WebP and GIF for [`Bitmap::decode`](crate::render::Bitmap::decode)
//! (features `image-webp`, `image-gif`; both decoders need `std`). Same
//! contract as PNG/JPEG: the header's size is checked before pixels are
//! allocated, broken files are errors.

extern crate std;
use alloc::vec::Vec;

use super::{checked, DecodeError};

/// Decoded pixels: width, height, pixel count, straight RGBA or RGB bytes,
/// and whether there is alpha.
pub(super) type Decoded = (usize, usize, usize, Vec<u8>, bool);

/// Whether `bytes` are a WebP file.
pub(super) fn is_webp(bytes: &[u8]) -> bool {
    bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP"
}

/// Whether `bytes` are a GIF file.
pub(super) fn is_gif(bytes: &[u8]) -> bool {
    bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a")
}

/// A WebP image (the first frame of an animation).
#[cfg(feature = "image-webp")]
pub(super) fn webp(bytes: &[u8]) -> Result<Decoded, DecodeError> {
    let mut d = image_webp::WebPDecoder::new(std::io::Cursor::new(bytes))
        .map_err(|_| DecodeError::Corrupt)?;
    let (w, h) = d.dimensions();
    let (w, h) = (w as usize, h as usize);
    let count = checked(w, h)?;
    // The decoder sizes its buffers from each frame's own header before
    // comparing it with the canvas: refuse frames larger than the canvas.
    if frames_exceed(bytes, w, h) {
        return Err(DecodeError::Corrupt);
    }
    let alpha = d.has_alpha();
    let len = d.output_buffer_size().ok_or(DecodeError::TooLarge)?;
    if len != count * if alpha { 4 } else { 3 } {
        return Err(DecodeError::Corrupt);
    }
    let mut pixels = alloc::vec![0; len];
    d.read_image(&mut pixels)
        .map_err(|_| DecodeError::Corrupt)?;
    Ok((w, h, count, pixels, alpha))
}

/// Whether a `VP8 `/`VP8L` bitstream in `bytes` (top level or in an
/// animation frame) claims a size beyond the `w` × `h` canvas.
#[cfg(feature = "image-webp")]
pub(super) fn frames_exceed(bytes: &[u8], w: usize, h: usize) -> bool {
    /// The chunks in `data`: `(fourcc, body)`.
    fn chunks(mut data: &[u8]) -> impl Iterator<Item = (&[u8], &[u8])> {
        core::iter::from_fn(move || {
            let len = u32::from_le_bytes(data.get(4..8)?.try_into().ok()?) as usize;
            let body = data.get(8..8usize.checked_add(len)?)?;
            let fourcc = &data[..4];
            data = data.get((8 + len + (len & 1)).min(data.len())..)?;
            Some((fourcc, body))
        })
    }
    fn size(fourcc: &[u8], body: &[u8]) -> Option<(usize, usize)> {
        let u16le = |at: usize| {
            Some(usize::from(u16::from_le_bytes(
                body.get(at..at + 2)?.try_into().ok()?,
            )))
        };
        match fourcc {
            b"VP8 " => Some((u16le(6)? & 0x3fff, u16le(8)? & 0x3fff)),
            b"VP8L" => {
                let bits = u32::from_le_bytes(body.get(1..5)?.try_into().ok()?);
                Some((
                    (bits & 0x3fff) as usize + 1,
                    ((bits >> 14) & 0x3fff) as usize + 1,
                ))
            }
            _ => None,
        }
    }
    let Some(top) = bytes.get(12..) else {
        return false;
    };
    chunks(top).any(|(fourcc, body)| {
        let inner = if fourcc == b"ANMF" {
            body.get(16..).unwrap_or(&[])
        } else {
            &[]
        };
        let frames = core::iter::once((fourcc, body)).chain(chunks(inner));
        frames
            .filter_map(|(f, b)| size(f, b))
            .any(|(fw, fh)| fw > w || fh > h)
    })
}

/// A GIF's first frame, placed on its logical screen (transparent around).
#[cfg(feature = "image-gif")]
pub(super) fn gif(bytes: &[u8]) -> Result<Decoded, DecodeError> {
    let mut options = gif::DecodeOptions::new();
    options.set_color_output(gif::ColorOutput::RGBA);
    let limit = core::num::NonZeroU64::new(super::MAX_BYTES as u64).ok_or(DecodeError::TooLarge)?;
    options.set_memory_limit(gif::MemoryLimit::Bytes(limit));
    let mut d = options.read_info(bytes).map_err(|_| DecodeError::Corrupt)?;
    let (w, h) = (usize::from(d.width()), usize::from(d.height()));
    let count = checked(w, h)?;
    let frame = d.read_next_frame().map_err(|_| DecodeError::Corrupt)?;
    let frame = frame.ok_or(DecodeError::Corrupt)?;
    let (fx, fy) = (usize::from(frame.left), usize::from(frame.top));
    let (fw, fh) = (usize::from(frame.width), usize::from(frame.height));
    if frame.buffer.len() != fw * fh * 4 {
        return Err(DecodeError::Corrupt);
    }
    let mut pixels = alloc::vec![0; count * 4];
    // The part of the frame on the screen (a frame may overhang it, or lie
    // wholly off it).
    let cols = fw.min(w.saturating_sub(fx));
    let rows = if cols == 0 {
        0
    } else {
        fh.min(h.saturating_sub(fy))
    };
    for row in 0..rows {
        let src = &frame.buffer[row * fw * 4..][..cols * 4];
        let at = ((fy + row) * w + fx) * 4;
        pixels[at..at + cols * 4].copy_from_slice(src);
    }
    Ok((w, h, count, pixels, true))
}
