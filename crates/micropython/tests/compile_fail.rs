//! Programs that the compiler must refuse. Each one would use the interpreter or an object at a
//! wrong time or place.
//!
//! The recorded error texts are those of stable Rust. After a change of the compiler, record them
//! with `TRYBUILD=overwrite`, and read each reason again.

#[test]
fn compile_fail() {
    trybuild::TestCases::new().compile_fail("tests/compile_fail/*.rs");
}
