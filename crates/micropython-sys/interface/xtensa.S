// Non-local jumps for Xtensa with register windows.
//
// A call rotates the register file. The processor writes the registers of a caller to the
// stack only when another function needs them ("spill"), and reads them back when the
// function returns to a caller that is not in the register file. For a function that uses
// `call8`, as GCC does for each call:
//   - a0-a3 of a function are in the 16 bytes below the stack pointer of the function that it
//     calls. a0 is the return address, and a1 is the stack pointer.
//   - a4-a7 of a function are 32 bytes below the stack pointer of its caller.
//
// `micropython_set_jump` spills the caller and copies its registers from these two places.
// `micropython_long_jump` writes them back and returns with the saved return address. The
// caller is not in the register file, so the processor loads its registers from the stack.
// At each instruction the stack is valid for an interrupt that spills the registers.
//
// A function that calls `micropython_set_jump` must not call `alloca` after it: that would
// move the place where the registers of its own caller are.
#if defined(__XTENSA_WINDOWED_ABI__)

    .section .text.micropython_windows, "ax"

// Seven nested calls and the function that calls this one use all 64 registers. This puts the
// registers of all other callers on the stack.
    .align 4
    .global micropython_spill_windows
    .type micropython_spill_windows, @function
micropython_spill_windows:
    entry   a1, 32
    movi    a10, 5
    call8   .Lspill
    retw
    .size micropython_spill_windows, . - micropython_spill_windows

// void micropython_clear_windows(int depth)
//
// Write 0 to the registers of `depth` + 1 nested calls. With 6, these are all registers that the
// caller does not use. A function does not write each of its registers, and a spill then puts the
// values that an earlier function left there on the stack.
    .align 4
    .global micropython_clear_windows
    .type micropython_clear_windows, @function
micropython_clear_windows:
    entry   a1, 32
    movi    a3, 0
    movi    a4, 0
    movi    a5, 0
    movi    a6, 0
    movi    a7, 0
    beqz    a2, 1f
    addi    a10, a2, -1
    call8   micropython_clear_windows
1:
    retw
    .size micropython_clear_windows, . - micropython_clear_windows

    .align 4
.Lspill:
    entry   a1, 32
    movi    a7, 0
    addi    a10, a2, -1
    beqz    a2, 1f
    call8   .Lspill
1:
    retw

// int micropython_set_jump(void *buffer[9])
    .align 4
    .global micropython_set_jump
    .type micropython_set_jump, @function
micropython_set_jump:
    entry   a1, 32
    call8   micropython_spill_windows
    addi    a3, a1, -16
    l32i    a4, a3, 0
    l32i    a5, a3, 4           // The stack pointer of the caller.
    l32i    a6, a3, 8
    l32i    a7, a3, 12
    s32i    a4, a2, 0
    s32i    a5, a2, 4
    s32i    a6, a2, 8
    s32i    a7, a2, 12
    addi    a3, a5, -16
    l32i    a3, a3, 4           // The stack pointer of the caller of the caller.
    addi    a3, a3, -32
    l32i    a4, a3, 0
    l32i    a5, a3, 4
    l32i    a6, a3, 8
    l32i    a7, a3, 12
    s32i    a4, a2, 16
    s32i    a5, a2, 20
    s32i    a6, a2, 24
    s32i    a7, a2, 28
    s32i    a0, a2, 32
    movi    a2, 0
    retw
    .size micropython_set_jump, . - micropython_set_jump

// void micropython_long_jump(void *buffer[9], int value)
    .align 4
    .global micropython_long_jump
    .type micropython_long_jump, @function
micropython_long_jump:
    entry   a1, 32
    call8   micropython_spill_windows
    // The caller of the caller is still active, so its stack pointer is in its place.
    l32i    a4, a2, 4
    addi    a4, a4, -16
    l32i    a4, a4, 4
    addi    a4, a4, -32
    l32i    a5, a2, 16
    l32i    a6, a2, 20
    s32i    a5, a4, 0
    s32i    a6, a4, 4
    l32i    a5, a2, 24
    l32i    a6, a2, 28
    s32i    a5, a4, 8
    s32i    a6, a4, 12
    addi    a4, a1, -16
    l32i    a5, a2, 0
    l32i    a6, a2, 4
    s32i    a5, a4, 0
    s32i    a6, a4, 4
    l32i    a5, a2, 8
    l32i    a6, a2, 12
    s32i    a5, a4, 8
    s32i    a6, a4, 12
    l32i    a0, a2, 32
    mov     a2, a3
    retw
    .size micropython_long_jump, . - micropython_long_jump

#endif
