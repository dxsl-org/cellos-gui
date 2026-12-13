// SPDX-License-Identifier: MPL-2.0
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
//! Shaping cost per word, cold (a new word every call) and from the run
//! cache: `cargo test --release -p lipos-text -- --ignored --nocapture bench_shape`.

extern crate std;

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use std::time::Instant;

use crate::fonts::{FontId, Fonts};

const WORDS: usize = 20_000;

#[test]
#[ignore = "benchmark: run with --release --ignored --nocapture"]
fn bench_shape() {
    let fonts = Fonts::new();
    // Distinct words (suffixes defeat the cache), Vietnamese and Latin.
    let words: Vec<String> = (0..WORDS)
        .map(|i| format!("{}{i}", ["Tiếng", "Việt", "shaping", "AVATAR"][i % 4]))
        .collect();
    let start = Instant::now();
    for w in &words {
        fonts.shape_cached(w, FontId::UI, 16.0, 0.0);
    }
    let cold = start.elapsed().as_secs_f64() * 1e6 / WORDS as f64;
    let hot_words = &words[..256];
    let start = Instant::now();
    for _ in 0..WORDS / hot_words.len() {
        for w in hot_words {
            fonts.shape_cached(w, FontId::UI, 16.0, 0.0);
        }
    }
    let hot = start.elapsed().as_secs_f64() * 1e6 / WORDS as f64;
    std::println!("shape per word: cold {cold:.2} µs, cached {hot:.3} µs");
}
