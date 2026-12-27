// SPDX-License-Identifier: MIT
//! Content parsers and Cellos resource-loader glue delegating to `ocel-readability`
//! and `lipos-html`.

extern crate alloc;
use alloc::string::String;
use alloc::vec::Vec;

pub use lipos_html::{syntax, web};
pub use ocel_readability::{readability, DecodedImage, DocFormat, DocNode};

pub mod html {
    pub use ocel_readability::html::{resource_references_checked, HtmlOutput, ScriptSource};

    #[cfg_attr(not(test), allow(dead_code))]
    pub fn parse_html(input: &str) -> HtmlOutput {
        parse_html_with_base(input, None)
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub fn parse_html_with_base(input: &str, base_url: Option<&str>) -> HtmlOutput {
        let mut loader = super::cellos_image_loader;
        ocel_readability::html::parse_html_with_loader(input, base_url, Some(&mut loader))
    }

    pub fn parse_html_with_base_checked(
        input: &str,
        base_url: Option<&str>,
    ) -> Result<HtmlOutput, alloc::string::String> {
        let mut loader = super::cellos_image_loader;
        ocel_readability::html::parse_html_with_loader_checked(input, base_url, Some(&mut loader))
    }

    pub fn arena_to_doc_nodes_with_base(
        arena: &dom_arena::DocumentArena,
        base_url: Option<&str>,
    ) -> alloc::vec::Vec<ocel_readability::DocNode> {
        let mut loader = super::cellos_image_loader;
        ocel_readability::html::arena_to_doc_nodes_with_loader(arena, base_url, Some(&mut loader))
    }
}

pub mod markdown {
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn parse_markdown(input: &str) -> alloc::vec::Vec<ocel_readability::DocNode> {
        parse_markdown_with_base(input, None)
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub fn parse_markdown_with_base(
        input: &str,
        base_url: Option<&str>,
    ) -> alloc::vec::Vec<ocel_readability::DocNode> {
        let mut loader = super::cellos_image_loader;
        ocel_readability::markdown::parse_markdown_with_loader(input, base_url, Some(&mut loader))
    }
}

pub mod feed {
    pub fn parse_feed_to_nodes(
        content: &str,
        base_url: Option<&str>,
    ) -> alloc::vec::Vec<ocel_readability::DocNode> {
        let resolver = |base: &str, rel: &str| crate::resources::resolve(base, rel).ok();
        ocel_readability::feed::parse_feed_to_nodes_with_resolver(
            content,
            base_url,
            Some(&resolver),
        )
    }
}

fn cellos_image_loader(base_url: Option<&str>, src: &str) -> Option<DecodedImage> {
    let base = base_url?;
    if base.is_empty() {
        return None;
    }
    let bytes = crate::resources::load_binary(base, src).ok()?;
    match crate::image::decode(&bytes) {
        Some(img) => Some(DecodedImage {
            width: img.width,
            height: img.height,
            pixels: img.pixels,
        }),
        None => {
            ostd::io::println(&alloc::format!("[ocel] image decode failed for: {}", src));
            None
        }
    }
}

/// Parsed document nodes, discovered scripts, and the DOM arena for HTML documents.
pub type ParsedContent = (
    Vec<DocNode>,
    Vec<html::ScriptSource>,
    Option<dom_arena::DocumentArena>,
);

#[allow(dead_code)]
pub fn parse_content(format: DocFormat, content: &str) -> ParsedContent {
    parse_content_with_base(format, content, None)
}

pub fn parse_content_with_base(
    format: DocFormat,
    content: &str,
    base_url: Option<&str>,
) -> ParsedContent {
    let mut loader = cellos_image_loader;
    let resolver = |base: &str, rel: &str| crate::resources::resolve(base, rel).ok();
    ocel_readability::parse_content_with_loader(
        format,
        content,
        base_url,
        Some(&mut loader),
        Some(&resolver),
    )
}

pub fn parse_content_with_base_checked(
    format: DocFormat,
    content: &str,
    base_url: Option<&str>,
) -> Result<ParsedContent, String> {
    crate::budget::validate_text(content)?;
    if matches!(format, DocFormat::Html) {
        let output = html::parse_html_with_base_checked(content, base_url)?;
        return Ok((output.nodes, output.scripts, Some(output.arena)));
    }
    if matches!(format, DocFormat::Feed) {
        return Ok((
            feed::parse_feed_to_nodes(content, base_url),
            Vec::new(),
            None,
        ));
    }
    if content.lines().count() > crate::budget::MAX_DOM_NODES {
        return Err(String::from("Document exceeds node/line budget"));
    }
    if matches!(format, DocFormat::Markdown) {
        crate::budget::validate_markdown(content)?;
        let mut images = Vec::new();
        let mut fenced = false;
        for line in content.lines() {
            let line = line.trim();
            if line.starts_with("```") {
                fenced = !fenced;
                continue;
            }
            if fenced {
                continue;
            }
            if line.starts_with("![") && line.ends_with(')') {
                if let Some(end) = line.find("](") {
                    images.push(&line[end + 2..line.len() - 1]);
                }
            }
        }
        validate_images(base_url, images.into_iter())?;
    }
    Ok(parse_content_with_base(format, content, base_url))
}

fn validate_images<'a>(
    base: Option<&str>,
    urls: impl Iterator<Item = &'a str>,
) -> Result<(), String> {
    let mut count = 0usize;
    let mut bytes = 0usize;
    for url in urls {
        count += 1;
        if count > crate::budget::MAX_IMAGES {
            return Err(String::from("Document exceeds image count budget"));
        }
        if let Some(base) = base {
            if let Ok(data) = crate::resources::load_binary(base, url) {
                match crate::budget::image_bytes(&data) {
                    Ok(size) => {
                        bytes = bytes
                            .checked_add(size)
                            .ok_or_else(|| String::from("Image budget overflow"))?;
                        if bytes > crate::budget::MAX_IMAGE_TOTAL_BYTES {
                            return Err(String::from("Document exceeds decoded image byte budget"));
                        }
                    }
                    Err(error) if error.contains("budget") => return Err(error),
                    Err(_) => {}
                }
            }
        }
    }
    Ok(())
}
