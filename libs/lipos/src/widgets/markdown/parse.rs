// SPDX-License-Identifier: MIT OR Apache-2.0
//! Markdown → blocks, ported from the v1 `MarkdownView` parser.
//!
//! Markdown is untrusted when an app renders a document: both passes are a
//! single forward scan (linear in the input), never recurse, and cap the list
//! indent, so nesting depth or line length cannot blow up time or memory.

extern crate alloc;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

use crate::widgets::text::TextSpan;

/// Deepest list indent kept; deeper items render at this level.
pub const MAX_LIST_INDENT: u8 = 16;

/// One parsed block.
#[derive(Clone, Debug, PartialEq)]
pub enum MarkdownBlock {
    Heading {
        level: u8,
        text: String,
    },
    Paragraph {
        spans: Vec<TextSpan>,
    },
    CodeBlock {
        lang: String,
        lines: Vec<String>,
    },
    ListItem {
        indent: u8,
        bullet: char,
        spans: Vec<TextSpan>,
    },
    Blockquote {
        spans: Vec<TextSpan>,
    },
    Rule,
}

/// Inline formatting: `code`, **bold**, *italic*, [link](url). An unclosed
/// marker runs to the end of the text.
pub fn parse_inlines(text: &str) -> Vec<TextSpan> {
    let mut spans = Vec::new();
    let mut chars = text.chars().peekable();
    let mut buf = String::new();
    let flush = |buf: &mut String, spans: &mut Vec<TextSpan>| {
        if !buf.is_empty() {
            spans.push(TextSpan::plain(core::mem::take(buf)));
        }
    };
    while let Some(c) = chars.next() {
        match c {
            '`' => {
                flush(&mut buf, &mut spans);
                let code: String = chars.by_ref().take_while(|&c| c != '`').collect();
                push_styled(&mut spans, TextSpan::code(code));
            }
            '*' if chars.peek() == Some(&'*') => {
                chars.next();
                flush(&mut buf, &mut spans);
                let mut bold = String::new();
                while let Some(inner) = chars.next() {
                    if inner == '*' && chars.peek() == Some(&'*') {
                        chars.next();
                        break;
                    }
                    bold.push(inner);
                }
                push_styled(&mut spans, TextSpan::bold(bold));
            }
            '*' => {
                flush(&mut buf, &mut spans);
                let italic: String = chars.by_ref().take_while(|&c| c != '*').collect();
                push_styled(&mut spans, TextSpan::italic(italic));
            }
            '[' => {
                flush(&mut buf, &mut spans);
                let label: String = chars.by_ref().take_while(|&c| c != ']').collect();
                let mut url = String::new();
                if chars.peek() == Some(&'(') {
                    chars.next();
                    url = chars.by_ref().take_while(|&c| c != ')').collect();
                }
                push_styled(&mut spans, TextSpan::link(label, url));
            }
            _ => buf.push(c),
        }
    }
    flush(&mut buf, &mut spans);
    spans
}

/// Keep a marked-up span only if it has text: empty markers (`` `` ``, `[]`)
/// would otherwise cost a span each.
fn push_styled(spans: &mut Vec<TextSpan>, span: TextSpan) {
    if !span.text.is_empty() {
        spans.push(span);
    }
}

/// Split a document into blocks, line by line.
pub fn parse(input: &str) -> Vec<MarkdownBlock> {
    let mut blocks = Vec::new();
    let mut code: Option<(String, Vec<String>)> = None;
    for line in input.lines() {
        let trimmed = line.trim();
        if let Some(lang) = trimmed.strip_prefix("```") {
            match code.take() {
                Some((lang, lines)) => blocks.push(MarkdownBlock::CodeBlock { lang, lines }),
                None => code = Some((lang.trim().to_string(), Vec::new())),
            }
            continue;
        }
        if let Some((_, lines)) = code.as_mut() {
            lines.push(String::from(line));
            continue;
        }
        if let Some(block) = parse_line(line, trimmed) {
            blocks.push(block);
        }
    }
    if let Some((lang, lines)) = code.filter(|(_, lines)| !lines.is_empty()) {
        blocks.push(MarkdownBlock::CodeBlock { lang, lines });
    }
    blocks
}

/// One line outside a code fence; `None` for a blank line.
fn parse_line(line: &str, trimmed: &str) -> Option<MarkdownBlock> {
    if trimmed.is_empty() {
        return None;
    }
    if matches!(trimmed, "---" | "***" | "___") {
        return Some(MarkdownBlock::Rule);
    }
    for (level, prefix) in [(1u8, "# "), (2, "## "), (3, "### "), (4, "#### ")] {
        if let Some(rest) = trimmed.strip_prefix(prefix) {
            return Some(MarkdownBlock::Heading {
                level,
                text: rest.trim().to_string(),
            });
        }
    }
    if let Some(rest) = trimmed.strip_prefix("> ") {
        return Some(MarkdownBlock::Blockquote {
            spans: parse_inlines(rest),
        });
    }
    if let Some(rest) = trimmed
        .strip_prefix("- ")
        .or_else(|| trimmed.strip_prefix("* "))
    {
        let leading = line.len() - line.trim_start().len();
        let indent = (leading / 2).min(MAX_LIST_INDENT as usize) as u8;
        return Some(MarkdownBlock::ListItem {
            indent,
            bullet: '*',
            spans: parse_inlines(rest),
        });
    }
    Some(MarkdownBlock::Paragraph {
        spans: parse_inlines(trimmed),
    })
}
