// SPDX-License-Identifier: MIT OR Apache-2.0
// A std binary using an inline component: no `extern crate alloc` needed.
use lipos::prelude::*;

lipos::lipos!(r#"
    component Counter {
        pub property <int> count: 0;
        Column {
            Text { text: "Count: \{count}"; }
            Button { text: "+1"; clicked => { count += 1; } }
        }
    }
"#);

fn main() {
    let counter = Counter::new();
    counter.count.set(3);
    let _node = counter.into_node();
}
