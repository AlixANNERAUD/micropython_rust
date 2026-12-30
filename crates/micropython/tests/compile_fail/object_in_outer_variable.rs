//! `run` keeps an object in a variable of the program.

use std::mem::MaybeUninit;

use micropython::*;

struct Silent;
impl Host for Silent {
    fn write(&mut self, _: &[u8]) {}
}

fn main() {
    let mut heap = [MaybeUninit::uninit(); 8192];
    let mut interpreter = Interpreter::new(&mut heap, Limits::default()).unwrap();
    let mut keep = None;
    interpreter.run(&mut Silent, |python| keep = Some(python.none().unwrap()));
    drop(keep);
}
