//! A variable of the thread keeps the access to the interpreter.

use std::cell::RefCell;
use std::mem::MaybeUninit;

use micropython::*;

struct Silent;
impl Host for Silent {
    fn write(&mut self, _: &[u8]) {}
}

thread_local! {
    static TOKEN: RefCell<Option<Python<'static>>> = const { RefCell::new(None) };
}

fn main() {
    let mut heap = [MaybeUninit::uninit(); 8192];
    let mut interpreter = Interpreter::new(&mut heap, Limits::default()).unwrap();
    TOKEN.with(|token| {
        interpreter.run(&mut Silent, |python| *token.borrow_mut() = Some(python));
    });
}
