//! As `size`, with the same script and no module for each set of features: `tools/measure.sh`
//! reads the flash cost of a feature from it.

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
    let limits = micropython::Limits::default();
    i32::from(!script::run_script(
        &mut heap,
        limits,
        script::SMALL_SCRIPT,
        b"",
    ))
}
