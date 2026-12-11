// SPDX-License-Identifier: MPL-2.0
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
//! Outline text for Lipos: the font registry ([`fonts`]), shaped lines
//! ([`run`]), a bounded glyph cache per font ([`font_atlas`]) and Unicode
//! normalization ([`typography`]). The bundled font bytes live in `lipos-fonts`.
#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]
#![deny(missing_docs)]

extern crate alloc;

pub mod font_atlas;
pub mod fonts;
pub mod layout;
pub mod run;
pub mod typography;
