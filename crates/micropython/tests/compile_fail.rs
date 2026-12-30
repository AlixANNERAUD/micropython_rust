//! Programs that the compiler must refuse. Each one would use the interpreter or an object at a
//! wrong time or place.
//!
//! The error texts change between Rust releases. `mise run test-compile-fail` uses the release that
//! recorded them. To use another release, change it in `mise.toml`, run the task with
//! `TRYBUILD=overwrite`, and read each reason again.

#[test]
#[ignore = "the error texts are those of one Rust release: `mise run test-compile-fail`"]
fn compile_fail() {
    trybuild::TestCases::new().compile_fail("tests/compile_fail/*.rs");
}
