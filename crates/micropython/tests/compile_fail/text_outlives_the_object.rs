//! The text of a string is used after the end of the object.

use std::mem::MaybeUninit;

use micropython::*;

struct Silent;
impl Host for Silent {
    fn write(&mut self, _: &[u8]) {}
}

fn main() {
    let mut heap = [MaybeUninit::uninit(); 8192];
    let mut interpreter = Interpreter::new(&mut heap, Limits::default()).unwrap();
    interpreter.run(&mut Silent, |python| {
        let object = python.object("text").unwrap();
        let text = object.as_str().unwrap();
        drop(object);
        println!("{text}");
    });
}
