// SPDX-License-Identifier: MIT OR Apache-2.0
//! Mnemonics: `&File` shows "File", underlines F while Alt is held, and
//! Alt+F activates it; `&&` is a literal `&`.

extern crate alloc;
use alloc::string::String;

/// A label split into what it shows and its access key.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Mnemonic {
    /// The label without the markers.
    pub(crate) text: String,
    /// Byte offset in `text` of the underlined character.
    pub(crate) at: Option<usize>,
    /// The access key, lower case.
    pub(crate) key: Option<char>,
}

/// `label` with its first `&x` taken as the access key `x`.
pub(crate) fn parse(label: &str) -> Mnemonic {
    let mut text = String::with_capacity(label.len());
    let (mut at, mut key) = (None, None);
    let mut chars = label.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '&' {
            text.push(c);
            continue;
        }
        match chars.next() {
            Some('&') => text.push('&'),
            // `& ` is a literal `&`, not an access key.
            Some(next) if next.is_whitespace() => {
                text.push('&');
                text.push(next);
            }
            Some(next) => {
                if key.is_none() {
                    at = Some(text.len());
                    key = Some(next.to_lowercase().next().unwrap_or(next));
                }
                text.push(next);
            }
            None => text.push('&'),
        }
    }
    Mnemonic { text, at, key }
}

impl Mnemonic {
    /// Where the underline goes: `(x offset, width)` from the text's left
    /// edge, measured with `measure`.
    pub(crate) fn underline(&self, measure: impl Fn(&str) -> f32) -> Option<(f32, f32)> {
        let at = self.at?;
        let ch = self.text[at..].chars().next()?;
        let x = measure(&self.text[..at]);
        Some((x, measure(&self.text[at..at + ch.len_utf8()])))
    }
}

/// The underline for a `span` (from [`Mnemonic::underline`]) of text drawn
/// with its top-left at `origin` in lines `line_h` tall.
pub(crate) fn underline_at(
    origin: crate::layout::Point,
    line_h: f32,
    (x, w): (f32, f32),
) -> (crate::layout::Point, crate::layout::Point) {
    let y = libm::floorf(origin.y + line_h * 0.86) + 0.5;
    (
        crate::layout::Point::new(origin.x + x, y),
        crate::layout::Point::new(origin.x + x + w, y),
    )
}

#[cfg(test)]
mod tests {
    use super::parse;

    #[test]
    fn double_ampersand_renders_literal() {
        let m = parse("Save && &Quit");
        assert_eq!(m.text, "Save & Quit");
        assert_eq!((m.at, m.key), (Some(7), Some('q')));
        assert_eq!(parse("Save & Close").text, "Save & Close");
        let plain = parse("R&&D");
        assert_eq!((plain.text.as_str(), plain.key), ("R&D", None));
        assert_eq!(parse("&File").key, Some('f'));
    }
}
