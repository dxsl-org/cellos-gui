//! PixelTarget wrappers over the CellOS Linear icon set
//! (`viui_raster::icons`).

use crate::target::PixelTarget;

pub use viui_raster::icons::{paint_icon, LineIcon, ICON_SIZE};

use super::{bgra, linear_canvas};
use crate::canvas::Color;
use wire::mime::MimeType;

/// Draw `icon` with its grid's top-left at `(x, y)`.
pub fn draw_icon(surf: &mut dyn PixelTarget, icon: LineIcon, x: i32, y: i32, color: Color) {
    paint_icon(&mut linear_canvas(surf), icon, x, y, bgra(color));
}

/// Draw `icon` centred in the box `(x, y, w, h)`, snapped to whole pixels.
pub fn draw_icon_centered(
    surf: &mut dyn PixelTarget,
    icon: LineIcon,
    (x, y, w, h): (i32, i32, u32, u32),
    color: Color,
) {
    let left = x + (w.saturating_sub(ICON_SIZE) / 2) as i32;
    let top = y + (h.saturating_sub(ICON_SIZE) / 2) as i32;
    draw_icon(surf, icon, left, top, color);
}

/// The icon that stands for files of type `mime` (launcher results, file lists).
pub const fn icon_for_mime(mime: MimeType) -> LineIcon {
    match mime {
        MimeType::TextHtml => LineIcon::Globe,
        MimeType::TextSource => LineIcon::Code,
        MimeType::ImagePng | MimeType::ImageJpeg | MimeType::ImagePpm => LineIcon::Image,
        MimeType::ApplicationElf => LineIcon::Application,
        MimeType::InodeDirectory => LineIcon::Folder,
        MimeType::TextPlain
        | MimeType::TextMarkdown
        | MimeType::ApplicationPdf
        | MimeType::Unknown => LineIcon::Document,
    }
}
