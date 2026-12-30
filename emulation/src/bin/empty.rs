//! A program without the interpreter: the flash and static RAM of the startup and the output.

#![no_std]
#![no_main]
// Only for the startup of Xtensa, whose toolchain is not a stable release.
#![cfg_attr(target_arch = "xtensa", feature(asm_experimental_arch))]

#[path = "../platform.rs"]
mod platform;

fn program() -> i32 {
    platform::println!("{}", core::hint::black_box(0));
    0
}
