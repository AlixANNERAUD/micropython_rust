//! The program whose flash we compare with the program `size` of `emulation/`.

#![no_std]
#![no_main]

#[path = "../heap.rs"]
mod heap;
#[path = "../../../../emulation/src/platform.rs"]
mod platform;
#[path = "../script.rs"]
mod script;

fn program() -> i32 {
    script::run();
    0
}
