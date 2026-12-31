//! Each thread can read a `static` class, so the function of a method must be `Sync`.

use std::cell::Cell;

use micropython::{Arguments, Error, Member, Object, Python};

/// Give the closure its signature.
fn function<F>(function: F) -> F
where
    F: for<'python> Fn(
        Python<'python>,
        Arguments<'_, 'python>,
    ) -> Result<Object<'python>, Error<'python>>,
{
    function
}

fn main() {
    let calls: &'static Cell<u32> = Box::leak(Box::new(Cell::new(0)));
    let count = Box::leak(Box::new(function(move |python, _| {
        calls.set(calls.get() + 1);
        python.none()
    })));
    Member::method(count);
}
