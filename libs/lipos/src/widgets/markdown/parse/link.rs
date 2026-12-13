// SPDX-License-Identifier: MIT OR Apache-2.0
//! Link destinations, autolinks, entities and backslash escapes.

extern crate alloc;
use alloc::{format, string::String};

/// Parenthesis nesting allowed in a bare link destination.
const MAX_PAREN_DEPTH: usize = 32;

fn skip_ws(b: &[u8], mut i: usize) -> usize {
    while b.get(i).is_some_and(|c| matches!(c, b' ' | b'\t' | b'\n')) {
        i += 1;
    }
    i
}

/// `(destination "title")` at `open` (the `(`): the destination, unescaped,
/// and the offset after the `)`.
pub(super) fn inline_destination(text: &str, open: usize) -> Option<(String, usize)> {
    let b = text.as_bytes();
    let mut i = skip_ws(b, open + 1);
    let url = if b.get(i) == Some(&b'<') {
        let start = i + 1;
        let mut j = start;
        loop {
            match *b.get(j)? {
                b'>' => break,
                b'\n' | b'<' => return None,
                b'\\' => j += 2,
                _ => j += 1,
            }
        }
        i = j + 1;
        unescape(&text[start..j])
    } else {
        let (start, mut depth) = (i, 0);
        while let Some(&c) = b.get(i) {
            match c {
                b'\\' if b.get(i + 1).is_some_and(u8::is_ascii_punctuation) => i += 1,
                b'(' => {
                    depth += 1;
                    if depth > MAX_PAREN_DEPTH {
                        return None;
                    }
                }
                b')' if depth == 0 => break,
                b')' => depth -= 1,
                c if c <= b' ' || c == 0x7f => break,
                _ => {}
            }
            i += 1;
        }
        if depth != 0 {
            return None;
        }
        unescape(&text[start..i])
    };
    let after_url = i;
    i = skip_ws(b, i);
    if i > after_url {
        if let Some(&quote @ (b'"' | b'\'' | b'(')) = b.get(i) {
            let close = if quote == b'(' { b')' } else { quote };
            let mut k = i + 1;
            loop {
                match *b.get(k)? {
                    c if c == close => break,
                    b'\\' => k += 2,
                    b'(' if quote == b'(' => return None,
                    _ => k += 1,
                }
            }
            i = skip_ws(b, k + 1);
        }
    }
    (b.get(i) == Some(&b')')).then_some((url, i + 1))
}

/// `<scheme:…>` or `<user@host>` at the start of `s`: URL, label and length.
pub(super) fn angle_autolink(s: &str) -> Option<(String, String, usize)> {
    let b = s.as_bytes();
    let scheme = b[1..]
        .iter()
        .take_while(|c| c.is_ascii_alphanumeric() || matches!(c, b'+' | b'.' | b'-'))
        .count();
    if b.get(1).is_some_and(u8::is_ascii_alphabetic)
        && (2..=32).contains(&scheme)
        && b.get(1 + scheme) == Some(&b':')
    {
        let end = 2
            + scheme
            + b[2 + scheme..]
                .iter()
                .take_while(|&&c| c > b' ' && c != b'<' && c != b'>')
                .count();
        if b.get(end) == Some(&b'>') {
            let uri = String::from(&s[1..end]);
            return Some((uri.clone(), uri, end + 1));
        }
        return None;
    }
    let local = b[1..]
        .iter()
        .take_while(|c| c.is_ascii_alphanumeric() || b".!#$%&'*+/=?^_`{|}~-".contains(c))
        .count();
    if local == 0 || b.get(1 + local) != Some(&b'@') {
        return None;
    }
    let host_start = 2 + local;
    let host = b[host_start..]
        .iter()
        .take_while(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'.'))
        .count();
    let host_text = &s[host_start..host_start + host];
    let labels_ok = host > 0
        && host_text
            .split('.')
            .all(|l| (1..=63).contains(&l.len()) && !l.starts_with('-') && !l.ends_with('-'));
    if !labels_ok || b.get(host_start + host) != Some(&b'>') {
        return None;
    }
    let addr = &s[1..host_start + host];
    Some((
        format!("mailto:{addr}"),
        String::from(addr),
        host_start + host + 1,
    ))
}

/// A GFM extended autolink (`www.…`, `http://…`, `https://…`) at the start of
/// `s`: URL and length, trailing punctuation left out.
pub(super) fn bare_autolink(s: &str) -> Option<(String, usize)> {
    let (scheme, www) = if s.starts_with("https://") {
        (8, false)
    } else if s.starts_with("http://") {
        (7, false)
    } else if s.starts_with("www.") {
        (0, true)
    } else {
        return None;
    };
    let b = s.as_bytes();
    let domain_len = b[scheme..]
        .iter()
        .take_while(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-' | b'.'))
        .count();
    let domain = s[scheme..scheme + domain_len].trim_end_matches('.');
    let segments = domain.split('.').count();
    let tail_ok = domain.rsplit('.').take(2).all(|seg| !seg.contains('_'));
    if domain.split('.').any(str::is_empty) || segments < if www { 2 } else { 1 } || !tail_ok {
        return None;
    }
    let mut end = scheme
        + domain_len
        + b[scheme + domain_len..]
            .iter()
            .take_while(|&&c| !c.is_ascii_whitespace() && c != b'<')
            .count();
    loop {
        match b[end - 1] {
            b'?' | b'!' | b'.' | b',' | b':' | b'*' | b'_' | b'~' => end -= 1,
            b')' => {
                let link = &b[..end];
                let open = link.iter().filter(|&&c| c == b'(').count();
                let close = link.iter().filter(|&&c| c == b')').count();
                if close <= open {
                    break;
                }
                end -= 1;
            }
            b';' => {
                let name = b[..end - 1]
                    .iter()
                    .rev()
                    .take_while(|c| c.is_ascii_alphanumeric())
                    .count();
                if name == 0 || end < name + 2 || b[end - 2 - name] != b'&' {
                    break;
                }
                end -= name + 2;
            }
            _ => break,
        }
        if end <= scheme + 1 {
            return None;
        }
    }
    let text = &s[..end];
    Some((
        if www {
            format!("http://{text}")
        } else {
            String::from(text)
        },
        end,
    ))
}

/// Named entities decoded; others stay text.
const ENTITIES: &[(&str, char)] = &[
    ("amp", '&'),
    ("lt", '<'),
    ("gt", '>'),
    ("quot", '"'),
    ("apos", '\''),
    ("nbsp", '\u{a0}'),
    ("copy", '©'),
    ("reg", '®'),
    ("trade", '™'),
    ("hellip", '…'),
    ("mdash", '—'),
    ("ndash", '–'),
    ("laquo", '«'),
    ("raquo", '»'),
    ("lsquo", '‘'),
    ("rsquo", '’'),
    ("ldquo", '“'),
    ("rdquo", '”'),
    ("middot", '·'),
    ("bull", '•'),
    ("times", '×'),
    ("divide", '÷'),
    ("deg", '°'),
    ("plusmn", '±'),
    ("para", '¶'),
    ("sect", '§'),
    ("euro", '€'),
    ("pound", '£'),
    ("yen", '¥'),
    ("cent", '¢'),
    ("larr", '←'),
    ("rarr", '→'),
    ("uarr", '↑'),
    ("darr", '↓'),
    ("harr", '↔'),
    ("ne", '≠'),
    ("le", '≤'),
    ("ge", '≥'),
    ("infin", '∞'),
    ("check", '✓'),
];

/// An entity (`&amp;`, `&#38;`, `&#x26;`) at the start of `s`: the
/// character and the entity's length.
pub(super) fn entity(s: &str) -> Option<(char, usize)> {
    let b = s.as_bytes();
    if b.get(1) == Some(&b'#') {
        let hex = matches!(b.get(2), Some(b'x' | b'X'));
        let from = 2 + usize::from(hex);
        let digits = b[from..]
            .iter()
            .take_while(|c| {
                if hex {
                    c.is_ascii_hexdigit()
                } else {
                    c.is_ascii_digit()
                }
            })
            .count();
        if digits == 0 || digits > if hex { 6 } else { 7 } || b.get(from + digits) != Some(&b';') {
            return None;
        }
        let value = u32::from_str_radix(&s[from..from + digits], if hex { 16 } else { 10 }).ok()?;
        let c = char::from_u32(value)
            .filter(|&c| c != '\0')
            .unwrap_or('\u{fffd}');
        return Some((c, from + digits + 1));
    }
    let name = b[1..]
        .iter()
        .take_while(|c| c.is_ascii_alphanumeric())
        .count();
    if name == 0 || b.get(1 + name) != Some(&b';') {
        return None;
    }
    let c = ENTITIES.iter().find(|(n, _)| *n == &s[1..1 + name])?.1;
    Some((c, name + 2))
}

/// Backslash escapes and entities resolved.
pub(super) fn unescape(s: &str) -> String {
    if !s.contains(['\\', '&']) {
        return String::from(s);
    }
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    let b = s.as_bytes();
    while i < b.len() {
        match b[i] {
            b'\\' if b.get(i + 1).is_some_and(u8::is_ascii_punctuation) => {
                out.push(b[i + 1] as char);
                i += 2;
            }
            b'&' => match entity(&s[i..]) {
                Some((c, len)) => {
                    out.push(c);
                    i += len;
                }
                None => {
                    out.push('&');
                    i += 1;
                }
            },
            b'\\' => {
                out.push('\\');
                i += 1;
            }
            _ => {
                let next = s[i..].find(['\\', '&']).map_or(s.len(), |n| i + n);
                out.push_str(&s[i..next]);
                i = next;
            }
        }
    }
    out
}
