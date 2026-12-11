// SPDX-License-Identifier: MIT OR Apache-2.0
//! `lipos!` expansions that must compile, and inputs that must fail with a
//! clear error (checked against the `.stderr` files).

#[test]
fn ui() {
    let t = trybuild::TestCases::new();
    t.pass("tests/ui/pass-*.rs");
    t.compile_fail("tests/ui/fail-*.rs");
}
