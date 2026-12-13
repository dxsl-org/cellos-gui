// SPDX-License-Identifier: MIT OR Apache-2.0
//! List item and task marker starts, which move the line cursor.

use super::line::{self, is_space, Line};

/// A list item starting at the cursor: its marker and the indent its
/// continuation lines need. Moves the cursor to the item's content. An item
/// interrupting a paragraph must not be empty and, if ordered, start at 1.
pub(super) fn list_item(ln: &mut Line, in_para: bool) -> Option<(line::Marker, usize)> {
    let marker = line::list_marker(ln.rest())?;
    let empty = ln.rest()[marker.width..].bytes().all(is_space);
    if in_para && ((marker.ordered && marker.start != 1) || empty) {
        return None;
    }
    let marker_indent = ln.indent;
    ln.advance_to_nonspace();
    ln.advance(marker.width, true);
    let saved = (ln.pos, ln.col, ln.partial_tab);
    let spaces_from = ln.col;
    loop {
        ln.advance(1, true);
        if ln.col - spaces_from >= 5 || !ln.on_space() {
            break;
        }
    }
    let spaces = ln.col - spaces_from;
    // 1–4 spaces set the content column; more start indented code in the
    // item, which then begins one space after the marker.
    let padding = if !(1..5).contains(&spaces) || ln.pos >= ln.text.len() {
        (ln.pos, ln.col, ln.partial_tab) = saved;
        ln.find_nonspace();
        if ln.on_space() {
            ln.advance(1, true);
        }
        marker.width + 1
    } else {
        marker.width + spaces
    };
    Some((marker, marker_indent + padding))
}

/// A GFM task marker (`[ ]`, `[x]`, `[X]`, then white space or the line end)
/// at most 3 spaces into an item's content; moves past it.
pub(super) fn task_marker(ln: &mut Line) -> Option<bool> {
    let b = ln.rest().as_bytes();
    if ln.indent > 3 || b.first() != Some(&b'[') || b.get(2) != Some(&b']') {
        return None;
    }
    let checked = match b.get(1)? {
        b' ' | b'\t' => false,
        b'x' | b'X' => true,
        _ => return None,
    };
    if b.get(3).is_some_and(|&c| !is_space(c)) {
        return None;
    }
    ln.advance_to_nonspace();
    ln.advance(3, false);
    ln.advance_to_nonspace();
    Some(checked)
}
