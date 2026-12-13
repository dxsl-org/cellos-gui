// SPDX-License-Identifier: MIT OR Apache-2.0
//! HTML block starts and ends (CommonMark §4.6). The HTML is kept as text,
//! never interpreted.

/// Tag names that start a kind-6 block (ended by a blank line).
const BLOCK_TAGS: &[&str] = &[
    "address",
    "article",
    "aside",
    "base",
    "basefont",
    "blockquote",
    "body",
    "caption",
    "center",
    "col",
    "colgroup",
    "dd",
    "details",
    "dialog",
    "dir",
    "div",
    "dl",
    "dt",
    "fieldset",
    "figcaption",
    "figure",
    "footer",
    "form",
    "frame",
    "frameset",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "head",
    "header",
    "hr",
    "html",
    "iframe",
    "legend",
    "li",
    "link",
    "main",
    "menu",
    "menuitem",
    "nav",
    "noframes",
    "ol",
    "optgroup",
    "option",
    "p",
    "param",
    "search",
    "section",
    "summary",
    "table",
    "tbody",
    "td",
    "tfoot",
    "th",
    "thead",
    "title",
    "tr",
    "track",
    "ul",
];

/// Kind-1 tags, whose block runs to the matching closing tag.
const RAW_TAGS: &[&str] = &["pre", "script", "style", "textarea"];

fn tag_name(s: &[u8]) -> usize {
    match s.first() {
        Some(b) if b.is_ascii_alphabetic() => {
            1 + s[1..]
                .iter()
                .take_while(|b| b.is_ascii_alphanumeric() || **b == b'-')
                .count()
        }
        _ => 0,
    }
}

fn eq_any(name: &[u8], list: &[&str]) -> bool {
    list.iter().any(|t| t.as_bytes().eq_ignore_ascii_case(name))
}

/// The kind (1–7) of an HTML block starting `s`; kind 7 cannot interrupt a
/// paragraph, so `in_paragraph` rules it out.
pub(super) fn block_start(s: &str, in_paragraph: bool) -> Option<u8> {
    let b = s.as_bytes();
    if b.first() != Some(&b'<') {
        return None;
    }
    let rest = &b[1..];
    if rest.starts_with(b"!--") {
        return Some(2);
    }
    if rest.first() == Some(&b'?') {
        return Some(3);
    }
    if rest.starts_with(b"![CDATA[") {
        return Some(5);
    }
    if rest.first() == Some(&b'!') && rest.get(1).is_some_and(u8::is_ascii_alphabetic) {
        return Some(4);
    }
    let closing = rest.first() == Some(&b'/');
    let name_at = usize::from(closing);
    let len = tag_name(&rest[name_at..]);
    if len == 0 {
        return None;
    }
    let name = &rest[name_at..name_at + len];
    let after = &rest[name_at + len..];
    let ends_name = |s: &[u8]| match s.first() {
        None | Some(b' ' | b'\t' | b'>') => true,
        Some(b'/') => s.get(1) == Some(&b'>'),
        _ => false,
    };
    if !closing
        && eq_any(name, RAW_TAGS)
        && matches!(after.first(), None | Some(b' ' | b'\t' | b'>'))
    {
        return Some(1);
    }
    if eq_any(name, BLOCK_TAGS) && ends_name(after) {
        return Some(6);
    }
    if !in_paragraph && complete_tag(after, closing) {
        return Some(7);
    }
    None
}

/// A tag's tail (after its name) that closes on this line with only white
/// space after it. Attribute syntax is checked loosely: quoted values may not
/// span lines.
fn complete_tag(mut s: &[u8], closing: bool) -> bool {
    let skip_ws = |s: &mut &[u8]| {
        let n = s.iter().take_while(|b| b.is_ascii_whitespace()).count();
        *s = &s[n..];
        n
    };
    if !closing {
        loop {
            let ws = skip_ws(&mut s);
            let name = s
                .iter()
                .take_while(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b':' | b'.' | b'-'))
                .count();
            if name == 0 || ws == 0 {
                break;
            }
            s = &s[name..];
            let mut look = s;
            skip_ws(&mut look);
            if look.first() == Some(&b'=') {
                look = &look[1..];
                skip_ws(&mut look);
                let n = match look.first() {
                    Some(&q @ (b'"' | b'\'')) => match look[1..].iter().position(|&b| b == q) {
                        Some(p) => p + 2,
                        None => return false,
                    },
                    _ => look
                        .iter()
                        .take_while(|b| !b.is_ascii_whitespace() && !b"\"'=<>`".contains(b))
                        .count(),
                };
                if n == 0 {
                    return false;
                }
                s = &look[n..];
            }
        }
    }
    skip_ws(&mut s);
    if !closing && s.first() == Some(&b'/') {
        s = &s[1..];
    }
    s.first() == Some(&b'>') && s[1..].iter().all(|b| b.is_ascii_whitespace())
}

/// The line ends an HTML block of `kind` 1–5 (kinds 6 and 7 end at a blank
/// line instead).
pub(super) fn block_end(kind: u8, line: &str) -> bool {
    match kind {
        1 => {
            let lower = line.as_bytes();
            RAW_TAGS.iter().any(|t| {
                lower.windows(t.len() + 3).any(|w| {
                    w.starts_with(b"</")
                        && w[2..2 + t.len()].eq_ignore_ascii_case(t.as_bytes())
                        && w[2 + t.len()] == b'>'
                })
            })
        }
        2 => line.contains("-->"),
        3 => line.contains("?>"),
        4 => line.contains('>'),
        5 => line.contains("]]>"),
        _ => false,
    }
}
