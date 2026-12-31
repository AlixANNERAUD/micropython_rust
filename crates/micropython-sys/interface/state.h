// The state that the source files of the interface share. `micropython_start` clears it.
#pragma once

#include "interface.h"
#include "py/bc.h"
#include "py/obj.h"

#if defined(__wasm__)
// A call of the virtual machine or of a Rust function that has not returned. See `webassembly.c`.
typedef struct _micropython_activation_t {
    struct _micropython_activation_t *outer;
    // The blocks that existed before the activation have smaller stamps.
    uint16_t first_stamp;
    // The new blocks of the finished inner activations since the last safe point of this one, without
    // the blocks of an activation that collected at its end.
    size_t waiting;
    // The number of new blocks and the number of collections at the start.
    size_t allocated;
    uint32_t collections;
} micropython_activation_t;
#endif

typedef struct {
    const micropython_functions_t *functions;
    void *host;
    uint32_t poll_interval;
    uint32_t poll_count;
    #if MICROPY_PY_TIME
    uint32_t sleep_interval;
    #endif
    // An abort started, and the outermost entry from Rust has not returned yet.
    bool aborting;
    // `poll` asked for a `KeyboardInterrupt`, and nothing raised it yet.
    bool keyboard_interrupt;
    #if MICROPYTHON_FEATURE_FILES || MICROPYTHON_FEATURE_SOCKET
    // The number of calls of `micropython_enter`.
    uint32_t run;
    #endif
    #if MICROPYTHON_FEATURE_ASYNCIO
    // The number of outermost operations of Rust.
    uint32_t operation;
    #endif
    // The parser reads the file with the number `file`, or `os` reads the directory with this number.
    bool file_open;
    uint32_t file;
    // The last byte of the input was `\r`.
    bool after_return;
    // The bottom of the frame of the outermost `protect`. The collector reads nothing above it.
    void *outermost;
    // The lowest address of the stack that the collector read since the last `micropython_clear_stack`.
    char *lowest;
    // MicroPython code runs, so `protect` refuses a call. This is false during `call` and `lookup`,
    // and `FORMATTING` during `write` of `micropython_print`.
    uint8_t running;
    // `micropython_enter` ran, and `micropython_leave` did not run yet.
    bool entered;
    // The program lost a call that did not end. The state of the interpreter is not valid.
    bool interrupted;
    // The innermost place of the last `MemoryError` whose traceback did not fit in the heap: the file,
    // the line and the function. `memory_error` is only for a comparison: the object can be free.
    const void *memory_error;
    size_t memory_place[3];
    #if defined(__wasm__)
    bool collection_necessary;
    // A block has the current stamp.
    bool stamp_used;
    // The stamp of each new block.
    uint16_t stamp;
    // One stamp for each block of the heap.
    uint16_t *stamps;
    // The innermost activation. The outermost one is `program`: no call is in progress.
    micropython_activation_t *activation;
    micropython_activation_t program;
    // The number of new blocks that causes a collection.
    size_t threshold;
    uint32_t collections;
    // The result of the last collection: the used blocks, the blocks that it kept only because they
    // are older than its activation, and the first stamp of that activation.
    size_t used;
    size_t kept;
    uint16_t kept_stamp;
    #endif
} micropython_state_t;

// No function of the host runs, so `micropython_write_output` can call one.
#define FORMATTING (2)

extern micropython_state_t micropython_state;

#define HOST(function, ...) micropython_state.functions->function(micropython_state.host, ##__VA_ARGS__)

// True if the result of the host is `-EAGAIN` and the program did not stop the script. Then call the host again.
bool micropython_wait_for_host(int32_t result);
// The same, and raise `KeyboardInterrupt` if `poll` asked for it.
bool micropython_wait_in_script(int32_t result);
// The error number in a negative result of the host.
int32_t micropython_error_number(int32_t result);
// Call `poll` of the host, but not each time.
void micropython_poll(void);
// Stop the script. The jump goes to the innermost entry from Rust.
MP_NORETURN void micropython_abort(void);
// Raise `KeyboardInterrupt` if `poll` asked for it. Call this only where the caller can raise any other
// exception: a loop that waits in a function of a script. `print` and the parser hold a state, so they only
// call `poll`.
void micropython_raise_interrupt(void);
// Close the file that the parser did not close, or the directory that `os` did not close, if there is one.
void micropython_close_file(void);
#if MICROPYTHON_FEATURE_FILES || MICROPYTHON_FEATURE_SOCKET
// `read(size)` and `readline(size)` of a file or a socket. See `streams.c`.
MP_DECLARE_CONST_FUN_OBJ_VAR_BETWEEN(micropython_read_object);
MP_DECLARE_CONST_FUN_OBJ_VAR_BETWEEN(micropython_read_line_object);
#endif
// Remove the modules that MicroPython did not make completely.
void micropython_forget_incomplete_modules(void);
// Fill the buffer with random bytes of the host. An error of the host raises `OSError`.
void micropython_random(uint8_t *buffer, size_t length);
// Make the module `random` take a new seed at its next use.
void micropython_random_reset(void);

// The functions for tracebacks that `vm.c` and `obj.c` call. See `interface.c`.
void micropython_add_traceback(mp_obj_t exception, qstr file, size_t line, qstr function);
void micropython_get_traceback(mp_obj_t exception, size_t *count, size_t **values);

// With `dynamic-modules`, `builtinimport.c` calls these functions. See `interface.c`.
mp_obj_t micropython_find_module(qstr name, bool extensible);
void micropython_load_path(mp_obj_t module, qstr name, mp_obj_t *dest);
// With `bytecode`, run the bytecode in the new module, and add the module to the loaded modules. After an
// exception or a stop, the name is not loaded. The data must stay valid until `micropython_stop`.
void micropython_run_bytecode(mp_module_context_t *module, qstr name, const uint8_t *data, size_t length);

// Keep a heap block alive until this line. The collector finds a block only by the address of its
// start. After the last use of that address, the compiler can drop it, although the program still
// uses an address inside the block.
static inline void micropython_keep_alive(const void *block) {
    __asm__ volatile ("" : : "r" (block) : "memory");
}

// Clear the part of the stack that is not in use now and that the collector read.
void micropython_clear_stack(void);

#if defined(__wasm__)
// The start and the end of a call of the virtual machine or of a Rust function.
void micropython_activate(micropython_activation_t *activation);
void micropython_deactivate(void);
// Take the space for the stamps from the heap. The result is the start of the other part.
void *micropython_collector_start(void *heap, size_t *length);
#endif

#if defined(__XTENSA_WINDOWED_ABI__)
// Write the registers of all callers to the stack.
void micropython_spill_windows(void);
// Clear the registers of `depth` + 1 nested calls.
void micropython_clear_windows(int depth);
#endif
