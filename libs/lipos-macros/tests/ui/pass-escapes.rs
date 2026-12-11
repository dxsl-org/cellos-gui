// SPDX-License-Identifier: MIT OR Apache-2.0
// An ordinary string literal is decoded by Rust's rules first: `\\{` is the
// two characters `\{` that start an interpolation, `\"` a quote.
lipos::lipos!("component Quote { property <string> who: \"Lipos\"; Text { text: \"\\\"\\{who}\\\" says hi\\\\n\"; } }");

fn main() {
    let _ = Quote::new();
}
