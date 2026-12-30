//! The program writes to the heap while the interpreter uses it.

use std::mem::MaybeUninit;

use micropython::*;

struct Silent;
impl Host for Silent {
    fn write(&mut self, _: &[u8]) {}
}

fn main() {
    let mut heap = [MaybeUninit::uninit(); 8192];
    let mut interpreter = Interpreter::new(&mut heap, Limits::default()).unwrap();
    heap[0] = MaybeUninit::new(0);
    interpreter.run(&mut Silent, |_| ());
}
