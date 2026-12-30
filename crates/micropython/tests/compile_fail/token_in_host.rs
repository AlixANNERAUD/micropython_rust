//! A host gets access to the interpreter that calls it.

use std::cell::RefCell;
use std::mem::MaybeUninit;

use micropython::*;

struct Hostile<'shared, 'python> {
    python: &'shared RefCell<Option<Python<'python>>>,
}
impl Host for Hostile<'_, '_> {
    fn write(&mut self, _: &[u8]) {
        let _ = self.python.borrow().unwrap().execute("a = 1");
    }
}

fn main() {
    let mut heap = [MaybeUninit::uninit(); 8192];
    let mut interpreter = Interpreter::new(&mut heap, Limits::default()).unwrap();
    let shared = RefCell::new(None);
    interpreter.run(&mut Hostile { python: &shared }, |python| {
        *shared.borrow_mut() = Some(python);
        python.execute("print(1)").unwrap();
    });
}
