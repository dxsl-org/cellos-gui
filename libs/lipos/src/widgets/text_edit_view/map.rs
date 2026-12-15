// SPDX-License-Identifier: MIT OR Apache-2.0
//! The text a `TextEdit` shows (masked for passwords, with the input
//! method's composition in place) and how its offsets map back to the
//! field's text.

extern crate alloc;
use alloc::{string::String, vec::Vec};

use super::MASK;

#[derive(Default)]
pub(super) struct Map {
    password: Option<Vec<usize>>,
    /// Where a composition is inserted (source byte) and its length.
    preedit: Option<(usize, usize)>,
}

impl Map {
    pub(super) fn source(&self, display: usize) -> usize {
        let at = match self.preedit {
            Some((at, len)) if display >= at + len => display - len,
            Some((at, _)) if display > at => at,
            _ => display,
        };
        match &self.password {
            Some(starts) => starts.get(at / MASK.len_utf8()).copied().unwrap_or(0),
            None => at,
        }
    }

    /// The display offset of source byte `source`, after a composition
    /// inserted before it.
    pub(super) fn shown(&self, source: usize) -> usize {
        let at = self.display(source);
        match self.preedit {
            Some((p, len)) if at > p => at + len,
            _ => at,
        }
    }

    pub(super) fn display(&self, source: usize) -> usize {
        match &self.password {
            Some(starts) => {
                starts
                    .iter()
                    .position(|&s| s >= source)
                    .unwrap_or(starts.len() - 1)
                    * MASK.len_utf8()
            }
            None => source,
        }
    }
}

/// The text a field shows and how its offsets map back to `text`.
pub(super) fn displayed(
    text: &str,
    preedit: Option<(&str, usize)>,
    password: bool,
) -> (String, Map) {
    let starts = password.then(|| {
        let mut s: Vec<usize> = text.char_indices().map(|(i, _)| i).collect();
        s.push(text.len());
        s
    });
    let mut shown = match &starts {
        Some(s) => core::iter::repeat_n(MASK, s.len() - 1).collect(),
        None => String::from(text),
    };
    let mut map = Map {
        password: starts,
        preedit: None,
    };
    if let Some((p, at)) = preedit.filter(|(p, _)| !p.is_empty()) {
        let at_display = map.display(at);
        shown.insert_str(at_display, p);
        map.preedit = Some((at_display, p.len()));
    }
    (shown, map)
}
