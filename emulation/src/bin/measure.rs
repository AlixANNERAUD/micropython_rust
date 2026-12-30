//! Searches the smallest heap and the smallest stack for the script of the measurements.
//!
//! It prints `heap=`, the smallest heap, `stack=`, the stack that the script uses with this heap,
//! and `limit=`, the smallest `Limits::stack`.

#![no_std]
#![no_main]
// Only for the startup of Xtensa, whose toolchain is not a stable release.
#![cfg_attr(target_arch = "xtensa", feature(asm_experimental_arch))]

#[path = "../platform.rs"]
mod platform;
#[path = "../script.rs"]
mod script;
#[path = "../search.rs"]
mod search;

use core::mem::MaybeUninit;

use micropython::Limits;
use search::smallest;

fn program() -> i32 {
    let mut heap = [MaybeUninit::uninit(); 48 * 1024];
    let limits = Limits::default();
    let size = smallest(heap.len(), |size| script::run(&mut heap[..size], limits));
    let limit = smallest(16 * 1024, |stack| {
        script::run(&mut heap, Limits { stack, ..limits })
    });
    let stack = platform::stack_used(|| assert!(script::run(&mut heap[..size], limits)));
    platform::println!("heap={size} stack={stack} limit={limit}");
    0
}
