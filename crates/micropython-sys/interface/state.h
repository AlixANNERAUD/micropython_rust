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
} micropython_state_t;

extern micropython_state_t micropython_state;

// Stop the script. The jump goes to the innermost entry from Rust.
MP_NORETURN void micropython_abort(void);
// Close the file that the parser did not close, if there is one.
void micropython_close_file(void);
// Remove the modules that MicroPython did not make completely.
void micropython_forget_incomplete_modules(void);

#if defined(__XTENSA_WINDOWED_ABI__)
// Write the registers of all callers to the stack.
void micropython_spill_windows(void);
#endif
