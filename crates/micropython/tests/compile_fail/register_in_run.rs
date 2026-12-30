//! A module is registered during `run`.

use std::mem::MaybeUninit;

use micropython::*;

struct Silent;
impl Host for Silent {
    fn write(&mut self, _: &[u8]) {}
}

fn main() {
    let mut heap = [MaybeUninit::uninit(); 8192];
    let mut interpreter = Interpreter::new(&mut heap, Limits::default()).unwrap();
    const EMPTY: Module = Module {
        name: "empty",
        entries: &[],
    };
    interpreter.run(&mut Silent, |_| {
        let _ = interpreter.register(&EMPTY);
    });
}
