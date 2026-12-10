// An ordinary string literal is decoded by Rust's rules first: `\\{` is the
// two characters `\{` that start an interpolation, `\"` a quote.
lipos::lps!("component Quote { property <string> who: \"Lipos\"; Text { text: \"\\\"\\{who}\\\" says hi\\\\n\"; } }");

fn main() {
    let _ = Quote::new();
}
