//! A function of a module keeps an argument after its end.

use std::cell::RefCell;

use micropython::*;

fn main() {
    let keep = RefCell::new(None);
    let entries = [(
        "keep",
        Value::Function(Function(&|python, arguments| {
            *keep.borrow_mut() = Some(arguments.get(0)?);
            python.none()
        })),
    )];
    let _module = Module {
        name: "host",
        entries: &entries,
    };
}
