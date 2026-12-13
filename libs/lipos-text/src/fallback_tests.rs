// SPDX-License-Identifier: MPL-2.0
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
use alloc::boxed::Box;
use alloc::rc::Rc;
use alloc::vec::Vec;
use core::cell::Cell;

use super::*;

/// Answers every character with `data` (or nothing), counting the calls.
struct Counting {
    data: Option<FontData>,
    calls: Rc<Cell<u32>>,
}

impl FallbackSource for Counting {
    fn font_for(&self, _: char) -> Option<FontData> {
        self.calls.set(self.calls.get() + 1);
        self.data
    }
}

fn fonts_with(data: Option<FontData>) -> (Fonts, Rc<Cell<u32>>) {
    let calls = Rc::new(Cell::new(0));
    let mut fonts = Fonts::new();
    fonts.set_fallback_source(Box::new(Counting {
        data,
        calls: Rc::clone(&calls),
    }));
    (fonts, calls)
}

const MONO: FontData = FontData {
    bytes: lipos_fonts::JETBRAINS_MONO_REGULAR,
    index: 0,
};

/// `faces` packed into one font collection (`.ttc`): each face's table
/// offsets moved by where its data lands in the file.
fn collection(faces: &[&[u8]]) -> &'static [u8] {
    let header = 12 + 4 * faces.len();
    let mut out = Vec::new();
    out.extend_from_slice(b"ttcf\0\x01\0\0");
    out.extend_from_slice(&(faces.len() as u32).to_be_bytes());
    let mut at = header;
    for face in faces {
        out.extend_from_slice(&(at as u32).to_be_bytes());
        at += face.len().next_multiple_of(4);
    }
    for face in faces {
        let base = out.len() as u32;
        let mut copy = face.to_vec();
        let tables = u16::from_be_bytes([copy[4], copy[5]]) as usize;
        for record in 0..tables {
            let o = 12 + record * 16 + 8;
            let offset = u32::from_be_bytes(copy[o..o + 4].try_into().unwrap());
            copy[o..o + 4].copy_from_slice(&(offset + base).to_be_bytes());
        }
        copy.resize(copy.len().next_multiple_of(4), 0);
        out.extend_from_slice(&copy);
    }
    Box::leak(out.into_boxed_slice())
}

#[test]
fn a_character_no_font_has_is_asked_for_once() {
    let (fonts, calls) = fonts_with(None);
    for _ in 0..2 {
        let run = fonts.shape("中中中", FontId::UI, 16.0);
        assert!(run
            .glyphs
            .iter()
            .all(|g| g.glyph == 0 && g.font == FontId::UI));
        fonts.runs.borrow_mut().clear();
    }
    assert_eq!(calls.get(), 1);
}

#[test]
fn a_found_face_draws_later_characters_without_asking_again() {
    // Inter has no box-drawing characters; JetBrains Mono has them all.
    let (fonts, calls) = fonts_with(Some(MONO));
    let run = fonts.shape("a│─┼", FontId::UI, 16.0);
    assert_eq!(calls.get(), 1, "the face found for │ also draws ─ and ┼");
    let found = run.glyphs[1].font;
    assert_ne!(found, FontId::UI);
    assert!(run.glyphs[1..]
        .iter()
        .all(|g| g.font == found && g.glyph != 0));
    let mono = Fonts::new().shape("│─┼", FontId::MONO, 16.0);
    let drawn = run.width - fonts.advance(FontId::UI, 'a', 16.0);
    assert!(
        (drawn - mono.width).abs() < 0.01,
        "{drawn} vs {}",
        mono.width
    );
}

#[test]
fn a_face_of_a_collection_is_read_at_its_index() {
    let ttc = collection(&[
        lipos_fonts::INTER_REGULAR,
        lipos_fonts::JETBRAINS_MONO_REGULAR,
    ]);
    let (fonts, _) = fonts_with(Some(FontData {
        bytes: ttc,
        index: 1,
    }));
    let run = fonts.shape("││", FontId::UI, 16.0);
    let mono = Fonts::new().shape("││", FontId::MONO, 16.0);
    let glyphs = |r: &TextRun| r.glyphs.iter().map(|g| (g.glyph, g.x)).collect::<Vec<_>>();
    assert_eq!(glyphs(&run), glyphs(&mono));
    assert_ne!(run.glyphs[0].glyph, 0);
}
