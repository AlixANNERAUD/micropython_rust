//! The state of a function ends before the interpreter.

use std::cell::Cell;
use std::mem::MaybeUninit;

use micropython::*;

struct Silent;
impl Host for Silent {
    fn write(&mut self, _: &[u8]) {}
}

fn main() {
    let mut heap = [MaybeUninit::uninit(); 8192];
    let mut interpreter = Interpreter::new(&mut heap, Limits::default()).unwrap();
    {
        let count = Cell::new(0);
        let entries = [(
            "count",
            Value::Function(Function(&|python, _| {
                count.set(count.get() + 1);
                python.none()
            })),
        )];
        let module = Module {
            name: "host",
            entries: &entries,
        };
        interpreter.register(&module).unwrap();
    }
    interpreter.run(&mut Silent, |python| python.execute("import host").is_ok());
}
