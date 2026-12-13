// SPDX-License-Identifier: MIT OR Apache-2.0
//! Helpers of the OS services: which URLs may be opened, clipboard images
//! between RGBA (the system) and BGRA (Lipos bitmaps).

use lipos::render::Bitmap;

/// Largest clipboard image side handed to the app, pixels (the system
/// clipboard has decoded it already; a bigger one is dropped).
pub(crate) const MAX_IMAGE_SIDE: usize = 8192;

/// `http`, `https`, `mailto` and `file` URLs only: never a custom scheme
/// handler or `javascript:`.
pub(crate) fn allowed_url(url: &str) -> bool {
    let scheme = url.split_once(':').map(|(s, _)| s.to_ascii_lowercase());
    matches!(
        scheme.as_deref(),
        Some("http" | "https" | "mailto" | "file")
    )
}

/// RGBA ⇄ BGRA in place.
fn swap_red_blue(pixels: &mut [u8]) {
    for px in pixels.as_chunks_mut::<4>().0 {
        px.swap(0, 2);
    }
}

/// A Lipos bitmap of `width × height` RGBA `bytes`; `None` if they do not
/// match or the image is too large.
pub(crate) fn bitmap_from_rgba(width: usize, height: usize, mut bytes: Vec<u8>) -> Option<Bitmap> {
    if width > MAX_IMAGE_SIDE || height > MAX_IMAGE_SIDE || bytes.len() != width * height * 4 {
        return None;
    }
    let mut bgra = core::mem::take(&mut bytes);
    swap_red_blue(&mut bgra);
    Bitmap::from_bgra(width as u32, height as u32, bgra)
}

/// `bitmap` as `(width, height, RGBA bytes)`.
pub(crate) fn rgba_from_bitmap(bitmap: &Bitmap) -> (usize, usize, Vec<u8>) {
    let mut rgba = bitmap.pixels().to_vec();
    swap_red_blue(&mut rgba);
    (bitmap.width() as usize, bitmap.height() as usize, rgba)
}

#[cfg(test)]
mod tests {
    use super::{allowed_url, bitmap_from_rgba, rgba_from_bitmap};

    #[test]
    fn open_url_rejects_unknown_scheme() {
        for ok in [
            "https://lipos.dev",
            "HTTP://x.org",
            "mailto:a@b.c",
            "file:///tmp/a.txt",
        ] {
            assert!(allowed_url(ok), "{ok}");
        }
        for bad in [
            "javascript:alert(1)",
            "vscode://x",
            "ms-settings:",
            "/etc/passwd",
            "",
        ] {
            assert!(!allowed_url(bad), "{bad}");
        }
    }

    #[test]
    fn clipboard_image_roundtrip_bgra() {
        let rgba = [255u8, 0, 0, 255, 0, 0, 255, 128]; // red, half blue
        let bitmap = bitmap_from_rgba(2, 1, rgba.to_vec()).expect("a bitmap");
        assert_eq!(&bitmap.pixels()[..4], &[0, 0, 255, 255], "BGRA red");
        assert_eq!(rgba_from_bitmap(&bitmap).2, rgba);
        assert!(
            bitmap_from_rgba(2, 2, rgba.to_vec()).is_none(),
            "wrong length"
        );
        assert!(
            bitmap_from_rgba(9000, 1, vec![0; 9000 * 4]).is_none(),
            "too large"
        );
    }
}
