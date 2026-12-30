// The state that the source files of the interface share. `micropython_start` clears it.
#pragma once

#include "interface.h"
#include "py/mpconfig.h"

typedef struct {
    const micropython_functions_t *functions;
    void *host;
    uint32_t poll_interval;
    uint32_t poll_count;
    // An abort started, and the outermost entry from Rust has not returned yet.
    bool aborting;
    bool file_open;
    // MicroPython code runs, so `protect` refuses a call. This is false during `call` and `lookup`,
    // and `FORMATTING` during `write` of `micropython_print`.
    uint8_t running;
    // `micropython_enter` ran, and `micropython_leave` did not run yet.
    bool entered;
    // The program lost a call that did not end. The state of the interpreter is not valid.
    bool interrupted;
} micropython_state_t;

// No function of the host runs, so `micropython_write_output` can call one.
#define FORMATTING (2)

extern micropython_state_t micropython_state;

// Stop the script. The jump goes to the innermost entry from Rust.
MP_NORETURN void micropython_abort(void);
// Close the file that the parser did not close, if there is one.
void micropython_close_file(void);
// Remove the modules that MicroPython did not make completely.
void micropython_forget_incomplete_modules(void);

// Keep a heap block alive until this line. The collector finds a block only by the address of its
// start. After the last use of that address, the compiler can drop it, although the program still
// uses an address inside the block.
static inline void micropython_keep_alive(const void *block) {
    __asm__ volatile ("" : : "r" (block) : "memory");
}

#if defined(__XTENSA_WINDOWED_ABI__)
// Write the registers of all callers to the stack.
void micropython_spill_windows(void);
#endif
