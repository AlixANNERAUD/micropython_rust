//! UPSTREAM(compiler-counts): the compiler counted the functions inside a function in 16 bits. The
//! table of the functions was then too small.

use std::mem::MaybeUninit;

use micropython_sys::OK;

use crate::common::*;

/// Here and not in `micropython`, because this crate knows about `collect-always`.
#[test]
#[cfg_attr(
    feature = "collect-always",
    ignore = "too many allocations to collect at each one"
)]
fn functions_inside_a_function() {
    let script = format!(
        "def f():\n{} return (lambda: 7)()\nassert f() == 7",
        " lambda: 0\n".repeat(65_536)
    );
    let _lock = lock();
    let mut heap = vec![MaybeUninit::uninit(); 32 * 1024 * 1024];
    assert_eq!(start(&mut heap), OK);
    run(&mut Host::default(), STACK_LIMIT, || {
        execute(&script).unwrap();
    });
    stop();
}
