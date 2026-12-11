// SPDX-License-Identifier: MIT OR Apache-2.0
//! Just enough XML for SVG icons: start, end and empty tags with their
//! attributes. Text, comments, declarations and CDATA are skipped.

/// One tag.
pub(crate) enum Tag<'a> {
    /// `<name a="1">`, or `<name a="1"/>` when `empty`.
    Start {
        name: &'a str,
        attrs: &'a str,
        empty: bool,
    },
    /// `</name>`
    End,
}

/// The tags of `src` in order; stops at the first malformed one.
pub(crate) fn tags(src: &str) -> impl Iterator<Item = Tag<'_>> {
    let mut rest = src;
    core::iter::from_fn(move || loop {
        let open = rest.find('<')?;
        rest = &rest[open..];
        for (start, end) in [
            ("<!--", "-->"),
            ("<![CDATA[", "]]>"),
            ("<?", "?>"),
            ("<!", ">"),
        ] {
            if rest.starts_with(start) {
                let close = rest.find(end)?;
                rest = &rest[close + end.len()..];
                break;
            }
        }
        if !rest.starts_with('<') || rest.starts_with("<!") || rest.starts_with("<?") {
            continue;
        }
        let close = tag_end(rest)?;
        let body = &rest[1..close];
        rest = &rest[close + 1..];
        if body.starts_with('/') {
            return Some(Tag::End);
        }
        let (body, empty) = match body.strip_suffix('/') {
            Some(b) => (b, true),
            None => (body, false),
        };
        let split = body.find(|c: char| c.is_whitespace()).unwrap_or(body.len());
        return Some(Tag::Start {
            name: &body[..split],
            attrs: &body[split..],
            empty,
        });
    })
}

/// The `>` closing the tag at the start of `s`, outside quoted values.
fn tag_end(s: &str) -> Option<usize> {
    let mut quote = None;
    for (i, c) in s.char_indices() {
        match (quote, c) {
            (None, '"' | '\'') => quote = Some(c),
            (Some(q), c) if c == q => quote = None,
            (None, '>') => return Some(i),
            _ => {}
        }
    }
    None
}

/// The attributes of a tag as `(name, value)`; `style="a: b; c: d"`
/// entries come after, as if they were attributes (they win).
pub(crate) fn attrs(s: &str) -> impl Iterator<Item = (&str, &str)> {
    let mut rest = s;
    let plain = core::iter::from_fn(move || {
        let eq = rest.find('=')?;
        let name = rest[..eq].trim();
        let after = rest[eq + 1..].trim_start();
        let q = after.chars().next().filter(|c| *c == '"' || *c == '\'')?;
        let end = after[1..].find(q)?;
        let value = &after[1..1 + end];
        rest = &after[end + 2..];
        Some((name, value))
    });
    let style = attr(s, "style").unwrap_or("");
    let styled = style.split(';').filter_map(|decl| {
        let (k, v) = decl.split_once(':')?;
        Some((k.trim(), v.trim()))
    });
    plain.filter(|(k, _)| *k != "style").chain(styled)
}

/// The value of attribute `name` in `s`.
pub(crate) fn attr<'a>(s: &'a str, name: &str) -> Option<&'a str> {
    let mut rest = s;
    loop {
        let eq = rest.find('=')?;
        let key = rest[..eq].trim();
        let after = rest[eq + 1..].trim_start();
        let q = after.chars().next().filter(|c| *c == '"' || *c == '\'')?;
        let end = after[1..].find(q)?;
        if key == name {
            return Some(&after[1..1 + end]);
        }
        rest = &after[end + 2..];
    }
}
