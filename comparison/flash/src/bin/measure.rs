//! Prints the heap and the stack that the script needs.

#![no_std]
#![no_main]

#[path = "../heap.rs"]
mod heap;
#[path = "../../../../emulation/src/platform.rs"]
mod platform;
#[path = "../script.rs"]
mod script;

fn program() -> i32 {
    let stack = platform::stack_used(script::run);
    platform::println!("heap={} stack={stack}", heap::largest());
    0
}
