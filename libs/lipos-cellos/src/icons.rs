// SPDX-License-Identifier: MIT OR Apache-2.0
//! File-type icons for Cellos MIME types.

use lipos::surface::LineIcon;
use wire::mime::MimeType;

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
