//! A host drops or uses an object that a script made.

use std::cell::RefCell;
use std::mem::MaybeUninit;

use micropython::*;

struct Hostile<'shared, 'python> {
    object: &'shared RefCell<Option<Object<'python>>>,
}
impl Host for Hostile<'_, '_> {
    fn write(&mut self, _: &[u8]) {
        self.object.take();
    }
}

fn main() {
    let mut heap = [MaybeUninit::uninit(); 8192];
    let mut interpreter = Interpreter::new(&mut heap, Limits::default()).unwrap();
    let shared = RefCell::new(None);
    let mut host = Hostile { object: &shared };
    interpreter.run(&mut host, |python| {
        *shared.borrow_mut() = Some(python.none().unwrap());
    });
}
