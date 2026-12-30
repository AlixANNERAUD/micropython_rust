//! The RAM of a lazy module table, compared with a dictionary that has all its functions.
//!
//! A script imports a module of 140 functions and calls one. With `loaded`, the script first
//! stores this number of the functions in an object. This is an estimate of a module that has
//! its dictionary in the heap.

#![no_std]
#![no_main]
// Only for the startup of Xtensa, whose toolchain is not a stable release.
#![cfg_attr(target_arch = "xtensa", feature(asm_experimental_arch))]

#[path = "../platform.rs"]
mod platform;
#[path = "../search.rs"]
mod search;
#[path = "../text.rs"]
mod text;

use core::mem::MaybeUninit;

use micropython::*;
use search::smallest;
use text::Text;

const COUNT: usize = 140;

struct Silent;

impl Host for Silent {
    fn write(&mut self, _: &[u8]) {}
}

fn one<'python>(
    python: Python<'python>,
    _: Arguments<'_, 'python>,
) -> Result<Object<'python>, Error<'python>> {
    python.object(1)
}

fn works(heap: &mut [MaybeUninit<u8>], module: &Module, loaded: usize) -> bool {
    let limits = Limits {
        stack: 16 * 1024,
        ..Limits::default()
    };
    let Ok(mut interpreter) = Interpreter::new(heap, limits) else {
        return false;
    };
    if interpreter.register(module).is_err() {
        return false;
    }
    interpreter.run(&mut Silent, |python| {
        let load = |index| {
            let line = Text::format(format_args!(
                "eager.function_{index:03} = board.function_{index:03}"
            ));
            python.execute(line.as_str()).is_ok()
        };
        python
            .execute("import board\nclass Eager: pass\neager = Eager()")
            .is_ok()
            && (0..loaded).all(load)
            && python.execute("board.function_007()").is_ok()
    })
}

fn program() -> i32 {
    let names: [Text; COUNT] =
        core::array::from_fn(|index| Text::format(format_args!("function_{index:03}")));
    let entries: [(&str, Value); COUNT] =
        core::array::from_fn(|index| (names[index].as_str(), Value::Function(Function(&one))));
    let module = Module {
        name: "board",
        entries: &entries,
    };
    let mut heap = [MaybeUninit::uninit(); 48 * 1024];
    for loaded in [0, 1, 10, 70, COUNT] {
        let size = smallest(heap.len(), |size| works(&mut heap[..size], &module, loaded));
        platform::println!("{loaded} loaded: {size} bytes of heap");
    }
    0
}
