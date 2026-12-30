//! An object of one `run` goes into another scope.

use micropython::*;

fn mix<'first, 'second>(first: Python<'first>, second: Object<'second>) {
    first.set_global("name", second).unwrap();
}

fn main() {}
