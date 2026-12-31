// The entry of the garbage collector. It finds the objects that only the C stack or the
// processor registers hold.
#include "state.h"
#include "py/gc.h"
#include "py/mpstate.h"

// `webassembly.c` has the collector for WebAssembly.
#if !defined(__wasm__)

// Scan the stack from this frame to the outermost `protect`. The frames of Rust functions that C called
// are below it, and can hold registers of C functions. This reads the frames of all callers, so
// AddressSanitizer must not check it. Each word goes through a local variable: the functions
// of MicroPython then read no memory that the sanitizer protects.
__attribute__((noinline, no_sanitize("address"))) static void scan_stack(void) {
    void *volatile word;
    void **slot = (void **)&word;
    // The scan reads outside `word`, which is undefined in C for a pointer to `word`. After this
    // line, the compiler does not know the origin of the pointer.
    __asm__ ("" : "+r" (slot));
    if ((char *)slot < micropython_state.lowest) {
        micropython_state.lowest = (char *)slot;
    }
    for (; slot < (void **)micropython_state.outermost; slot++) {
        word = *slot;
        gc_collect_root((void **)&word, 1);
    }
}

void gc_collect(void) {
    // The registers that a function must preserve can hold the only pointer to an object.
    // Put them in this frame. `scan_stack` starts below it.
    #if defined(__XTENSA_WINDOWED_ABI__)
    micropython_spill_windows();
    #else
    __builtin_unwind_init();
    #endif
    gc_collect_start();
    scan_stack();
    // This frame must exist during the scan. Without this line, the call could be a jump.
    __asm__ volatile ("" ::: "memory");
    gc_collect_end();
}

#endif
