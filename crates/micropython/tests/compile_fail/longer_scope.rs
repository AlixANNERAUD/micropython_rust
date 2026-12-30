//! The lifetime of an object is invariant.

use micropython::*;

fn shorten<'long: 'short, 'short>(object: Object<'long>) -> Object<'short> {
    object
}

fn main() {}
