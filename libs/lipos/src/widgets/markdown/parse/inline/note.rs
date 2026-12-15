// SPDX-License-Identifier: MIT OR Apache-2.0
//! A footnote reference closing in the inline pass.

extern crate alloc;
use alloc::string::String;

use super::{Bracket, Piece, Scanner};

impl Scanner<'_, '_> {
    /// `opener` and the text after it, up to the `]` just passed, are a
    /// reference to footnote `label`.
    pub(super) fn footnote(&mut self, opener: Bracket, label: String) {
        self.flush();
        self.delims.process(&mut self.pieces, opener.bottom);
        self.pieces.truncate(opener.piece);
        if opener.image {
            self.push_text("!", Piece::Text);
        }
        let text = String::from(&self.text[opener.src + 2..self.pos - 1]);
        self.pieces.push(Piece::Footnote { label, text });
        // As in pulldown-cmark, no earlier bracket opens a link any more.
        self.brackets.clear();
        self.link_floor = 0;
    }
}
