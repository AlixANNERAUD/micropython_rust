//! An object is used after the interpreter stops.

use std::mem::MaybeUninit;

use micropython::*;

struct Silent;
impl Host for Silent {
    fn write(&mut self, _: &[u8]) {}
}

fn main() {
    let mut heap = [MaybeUninit::uninit(); 8192];
    let mut interpreter = Interpreter::new(&mut heap, Limits::default()).unwrap();
    let mut keep: Vec<Object> = Vec::new();
    interpreter.run(&mut Silent, |python| keep.push(python.none().unwrap()));
    drop(interpreter);
    println!("{}", keep[0]);
}
