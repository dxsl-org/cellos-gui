// SPDX-License-Identifier: MIT OR Apache-2.0
// `lipos!` has no file to resolve an import against.
lipos::lipos!(
    r#"
import { Row } from "row.lipos";
component T { Text { } }
"#
);

fn main() {}
