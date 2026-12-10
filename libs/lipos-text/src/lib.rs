// SPDX-License-Identifier: MPL-2.0
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
//! Outline text for Lipos and the Cellos compositor: a bounded glyph atlas
//! (`font_atlas`) and the bundled faces with Unicode-normalized measuring and
//! drawing (`typography`). Moved from `ostd` unchanged; font bytes live in
//! `lipos-fonts`.
#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

extern crate alloc;

pub mod font_atlas;
pub mod typography;
