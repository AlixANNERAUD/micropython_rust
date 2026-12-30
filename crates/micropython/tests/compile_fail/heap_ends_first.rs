//! The heap ends before the interpreter.

use std::mem::MaybeUninit;

use micropython::*;

fn main() {
    let _interpreter = {
        let mut heap = [MaybeUninit::uninit(); 8192];
        Interpreter::new(&mut heap, Limits::default()).unwrap()
    };
}
