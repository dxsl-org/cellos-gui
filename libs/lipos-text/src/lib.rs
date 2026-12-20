// SPDX-License-Identifier: MPL-2.0
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
//! Outline text for Lipos: the font registry ([`fonts`]), lines shaped with
//! OpenType rules ([`run`], through HarfRust), bidirectional text
//! ([`bidi`], UAX #9), line breaking ([`layout`],
//! UAX #14), fonts found on demand ([`fallback`]), a bounded glyph cache per
//! font ([`font_atlas`]) and Unicode
//! normalization ([`typography`]). The bundled font bytes live in `lipos-fonts`.
#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]
#![deny(missing_docs)]

extern crate alloc;

pub mod bidi;
mod cache;
#[cfg(feature = "color-glyphs")]
mod color;
pub mod fallback;
pub mod font_atlas;
pub mod fonts;
pub mod layout;
pub mod placement;
pub mod run;
mod shape;
#[cfg(test)]
mod shape_bench;
pub mod typography;
