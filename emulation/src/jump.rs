//! A direct test of the jump of the C interface for Xtensa with register windows. It is in
//! assembly: Rust cannot call a function that returns twice.

#![allow(unsafe_code)]

// Sets `a4` to `a7`, saves the place, clears them and jumps back. The result has one in each byte.
core::arch::global_asm!(
    ".section .text.registers_after_jump, \"ax\"
    .global registers_after_jump
    .align 4
registers_after_jump:
    entry a1, 80          // The jump buffer is at a1. The top 32 bytes are for the register windows.
    movi a4, 4
    movi a5, 5
    movi a6, 6
    movi a7, 7
    mov a10, a1
    call8 micropython_set_jump
    bnez a10, 1f
    movi a4, 0
    movi a5, 0
    movi a6, 0
    movi a7, 0
    mov a10, a1
    movi a11, 1
    call8 micropython_long_jump
1:  slli a2, a4, 24
    slli a8, a5, 16
    or a2, a2, a8
    slli a8, a6, 8
    or a2, a2, a8
    or a2, a2, a7
    retw"
);

unsafe extern "C" {
    /// `0x04050607` if the jump restores `a4` to `a7`.
    pub safe fn registers_after_jump() -> u32;
}
