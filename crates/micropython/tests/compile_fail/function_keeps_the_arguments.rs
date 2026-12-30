//! A function of a module keeps the array of its arguments.

use std::cell::RefCell;

use micropython::*;

fn main() {
    let keep = RefCell::new(None);
    let _function = Function(&|python, arguments| {
        *keep.borrow_mut() = Some(arguments);
        python.none()
    });
}
