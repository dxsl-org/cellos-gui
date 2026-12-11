// SPDX-License-Identifier: MPL-2.0
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
//! Unicode normalization for measuring and drawing: decomposed and composed
//! input (for example Vietnamese typed either way) shape to the same glyphs.

use unicode_normalization::UnicodeNormalization;

pub use unicode_normalization::char::is_combining_mark;

/// Canonically compose text without allocating a copy of the complete string.
pub fn normalized_chars(text: &str) -> impl Iterator<Item = char> + '_ {
    text.nfc()
}
