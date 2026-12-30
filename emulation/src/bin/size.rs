//! The smallest program with one script: `tools/measure.sh` reads its flash and static RAM.

#![no_std]
#![no_main]
// Only for the startup of Xtensa, whose toolchain is not a stable release.
#![cfg_attr(target_arch = "xtensa", feature(asm_experimental_arch))]

#[path = "../platform.rs"]
mod platform;
#[path = "../script.rs"]
mod script;

use core::mem::MaybeUninit;

fn program() -> i32 {
    let mut heap = [MaybeUninit::uninit(); 32 * 1024];
    i32::from(!script::run(&mut heap, micropython::Limits::default()))
}
