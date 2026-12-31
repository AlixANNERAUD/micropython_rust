// The functions of `interface.h`.
//
// Each function that can raise is a call of `protect` with a body. No jump leaves `protect`, so
// no jump crosses a Rust frame.
#include <string.h>

#include "state.h"
#include "py/builtin.h"
#include "py/compile.h"
#include "py/cstack.h"
#include "py/gc.h"
#include "py/mperrno.h"
#include "py/objexcept.h"
#include "py/objint.h"
#include "py/objmodule.h"
#include "py/objstr.h"
#include "py/objtuple.h"
#include "py/objtype.h"
#include "py/repl.h"
#include "py/runtime.h"

// One block of the MicroPython heap. The list starts at a root pointer, so the collector finds
// each object, wherever Rust stores the address of the cell.
struct _micropython_cell_t {
    union {
        mp_obj_t object;
        // The place of a MEMORY status: the file in the lower half, and the function.
        size_t names;
    };
    micropython_cell_t *previous;
    micropython_cell_t *next;
    // The place of a MEMORY status. The block has space for this word.
    size_t line;
};
_Static_assert(sizeof(micropython_cell_t) <= MICROPY_BYTES_PER_GC_BLOCK, "a cell is one block");

MP_REGISTER_ROOT_POINTER(struct _micropython_cell_t *micropython_cells);

#define MAIN_DICTIONARY (&MP_STATE_VM(dict_main))

// UPSTREAM(#8): MicroPython's jump code does not restore all
// floating-point registers that a function must preserve, and Rust can use the others. This makes
// the compiler save them at the start of the function, and restore them at the end. GCC ignores
// the registers that the build reserves (`-ffixed-*`), so the C code must not change those.
// Remove this macro and `reserved_registers` in `build.rs` when the jump code saves all of them.
#if defined(__aarch64__)
#define SAVE_FLOAT_REGISTERS() __asm__ volatile ("" ::: "d8", "d9", "d10", "d11", "d12", "d13", "d14", "d15")
#elif defined(__arm__) && defined(__ARM_FP)
#define SAVE_FLOAT_REGISTERS() __asm__ volatile ("" ::: "d8", "d9", "d10", "d11", "d12", "d13", "d14", "d15")
#elif defined(__riscv_float_abi_single) || defined(__riscv_float_abi_double)
#define SAVE_FLOAT_REGISTERS() __asm__ volatile ("" ::: "fs0", "fs1", "fs2", "fs3", "fs4", "fs5", "fs6", "fs7", "fs8", "fs9", "fs10", "fs11")
#else
#define SAVE_FLOAT_REGISTERS()
#endif

// The arguments of a body.
typedef struct {
    const micropython_cell_t *cell;
    const micropython_cell_t *key;
    const micropython_cell_t *value;
    const void *data;
    size_t length;
    int32_t kind;
    int64_t integer;
    void *output;
    bool (*write)(void *context, const uint8_t *text, size_t length);
    // The operation runs a script or a function, so `protect` clears the place of its frames.
    bool runs_code;
} request_t;

// The result is MP_OBJ_NULL if there is no object.
typedef mp_obj_t (*body_t)(const request_t *request);

static int32_t exception_status(mp_obj_t exception) {
    if (mp_obj_exception_match(exception, MP_OBJ_FROM_PTR(&mp_type_MemoryError))) {
        return MICROPYTHON_MEMORY;
    }
    if (mp_obj_exception_match(exception, MP_OBJ_FROM_PTR(&mp_type_SystemExit))) {
        return MICROPYTHON_EXIT;
    }
    return MICROPYTHON_EXCEPTION;
}

// The functions that ended left addresses on the stack. A later function can use this place and not
// write each word of it. The collector then finds an old address there, and keeps garbage alive.
//
// Write 0 from the frame of this function down to `lowest`. The collector read this memory, or
// `clear_next_frames` selected it.
#if defined(__wasm__)
// Without the guard of `-fstack-protector-all`, this function has no frame, and leaves no word out. No
// interrupt uses the stack, so it can write below the frame of its caller.
MP_NOINLINE __attribute__((no_stack_protector)) void micropython_clear_stack(void) {
    char *frame = __builtin_frame_address(0);
    for (; micropython_state.lowest < frame; micropython_state.lowest += sizeof(void *)) {
        *(void *volatile *)micropython_state.lowest = NULL;
    }
}
#else
// For Xtensa, see `micropython_clear_windows`. In a measurement, an old address in a register kept garbage
// alive, but no test fails without this call.
MP_NOINLINE __attribute__((no_sanitize("address"))) void micropython_clear_stack(void) {
    char *frame = __builtin_frame_address(0);
    if (micropython_state.lowest < frame) {
        // With this size and alignment, no gap stays between the block and the frame of this function.
        size_t size = (size_t)(frame - micropython_state.lowest + 15) & ~(size_t)15;
        char *words = __builtin_alloca_with_align(size, 8 * sizeof(void *));
        memset(words, 0, size);
        __asm__ volatile ("" : : "r" (words) : "memory");
        #if defined(__XTENSA_WINDOWED_ABI__)
        micropython_clear_windows(6);
        #endif
        micropython_state.lowest = frame;
    }
}
#endif

// Clear the place of the frames from the caller to the virtual machine. They exist until the script ends.
// The size is less than the margin of the stack limit.
static inline __attribute__((always_inline)) void clear_next_frames(void) {
    micropython_state.lowest = (char *)__builtin_frame_address(0) - 512;
    micropython_clear_stack();
}

// The place of a `MemoryError` when the heap is full.
//
// MicroPython can keep a traceback in a static buffer (`MICROPY_ENABLE_EMERGENCY_EXCEPTION_BUF`). It
// is not in use here, because it does not know its owner: with two exceptions, the first one gets the
// place of the second one. `memory_place` is smaller and has an owner. The traceback of the exception
// refers to it, as to a traceback of one entry in the heap. A new exception has no traceback, and
// `exception.__traceback__ = None` sets the length to 0, but not for an instance of a subclass.
//
// An exception that lost `memory_place` to another one gets no other place, also when memory is free,
// until its traceback is removed. This is rare, and a correction needs more flash.
//
// The build script gives the names of the next two functions to the calls in `vm.c` and `obj.c`.

static mp_obj_exception_t *native_exception(mp_obj_t exception) {
    if (!mp_obj_is_native_exception_instance(exception)) {
        exception = ((mp_obj_instance_t *)MP_OBJ_TO_PTR(exception))->subobj[0];
    }
    return MP_OBJ_TO_PTR(exception);
}

// The virtual machine calls this for each function that the exception leaves, the innermost one first.
void micropython_add_traceback(mp_obj_t exception, qstr file, size_t line, qstr function) {
    mp_obj_exception_t *native = native_exception(exception);
    if (native->traceback_data == micropython_state.memory_place) {
        if (native->traceback_len != 0) {
            // The innermost place is there, or another exception took it.
            return;
        }
        native->traceback_data = NULL;
    }
    mp_obj_exception_add_traceback(exception, file, line, function);
    if (native->traceback_data == NULL && exception_status(exception) == MICROPYTHON_MEMORY) {
        micropython_state.memory_error = native;
        micropython_state.memory_place[0] = file;
        micropython_state.memory_place[1] = line;
        micropython_state.memory_place[2] = function;
        native->traceback_data = micropython_state.memory_place;
        native->traceback_alloc = 3;
        native->traceback_len = 3;
    }
}

void micropython_get_traceback(mp_obj_t exception, size_t *count, size_t **values) {
    mp_obj_exception_get_traceback(exception, count, values);
    if (*values == micropython_state.memory_place && micropython_state.memory_error != native_exception(exception)) {
        *count = 0;
    }
}

// A name of a place has half a word, so that the cell stays one block. This is sufficient: `port.c` refuses a
// name with a number of more than 16 bits.
#define NAME_BITS (4 * sizeof(size_t))
#define NAME_MASK (((size_t)1 << NAME_BITS) - 1)

// Move the place to the cell. A later error can use the exception object again: a script can raise it at
// another line, and the static object of MicroPython belongs to each error of a full heap.
static void move_place(micropython_cell_t *cell, mp_obj_t exception) {
    size_t count;
    size_t *traceback;
    micropython_get_traceback(exception, &count, &traceback);
    // The first entry is the innermost one: the file, the line and the function.
    if (count != 0) {
        cell->names = traceback[0] | traceback[2] << NAME_BITS;
        cell->line = traceback[1];
    }
    mp_obj_exception_clear_traceback(exception);
}

// More than 20 functions call this. A copy in each of them would use several kilobytes.
__attribute__((noinline)) static int32_t protect(body_t body, const request_t *request, micropython_cell_t **result) {
    SAVE_FLOAT_REGISTERS();
    *result = NULL;
    if (micropython_state.aborting) {
        return MICROPYTHON_ABORT;
    }
    // The usage is unsigned, so the limit also refuses a stack above `stack_top`. The collector can
    // scan the stack only if this function runs on the stack of `micropython_enter`.
    if (micropython_state.running || mp_cstack_usage() >= MP_STATE_THREAD(stack_limit)) {
        return MICROPYTHON_STACK;
    }
    // A coroutine stack can be an array in the range of `micropython_enter`. If it is above the last jump
    // point, the collector would not read the frames that wait.
    if (MP_STATE_THREAD(nlr_top) != NULL && (void *)MP_STATE_THREAD(nlr_top) < __builtin_frame_address(0)) {
        return MICROPYTHON_STACK;
    }
    micropython_state.running = true;
    // The frame of this function and those of the program hold only cells and dictionaries, which are
    // roots. An old word there can keep garbage alive for as long as the frame exists. The frame address
    // is the top of the frame on some targets, but `alloca` always gives the bottom.
    if (nlr_get_abort() == NULL) {
        micropython_state.outermost = __builtin_alloca(sizeof(void *));
        #if MICROPYTHON_FEATURE_ASYNCIO
        micropython_state.operation++;
        #endif
    }
    // A coroutine can have its own stack, so an address of another call has no meaning here.
    char *lowest = micropython_state.lowest;
    micropython_state.lowest = __builtin_frame_address(0);
    if (request != NULL && request->runs_code) {
        clear_next_frames();
    }
    #if defined(__wasm__)
    micropython_safe_point();
    #endif

    // Allocate the cell first: an exception then always has a place.
    micropython_cell_t *cell = m_new_obj_maybe(micropython_cell_t);
    #if defined(__wasm__)
    if (cell == NULL) {
        // The allocator asked for a collection.
        micropython_safe_point();
        cell = m_new_obj_maybe(micropython_cell_t);
    }
    micropython_activation_t *activation = micropython_state.activation;
    #endif
    if (cell == NULL) {
        micropython_state.lowest = lowest;
        micropython_state.running = false;
        return MICROPYTHON_MEMORY;
    }
    cell->object = MP_OBJ_NULL;
    cell->previous = NULL;
    cell->next = MP_STATE_VM(micropython_cells);
    if (cell->next != NULL) {
        cell->next->previous = cell;
    }
    MP_STATE_VM(micropython_cells) = cell;

    // An abort skips the code of MicroPython that restores these.
    mp_obj_dict_t *globals = mp_globals_get();
    mp_obj_dict_t *locals = mp_locals_get();
    uint16_t lock_depth = MP_STATE_THREAD(gc_lock_depth);
    nlr_buf_t *outer_abort = nlr_get_abort();

    // The compiler must not put the body in this frame, which the collector does not read.
    body_t volatile hidden_body = body;
    int32_t status;
    nlr_buf_t jump;
    if (nlr_push(&jump) == 0) {
        nlr_set_abort(&jump);
        mp_globals_set(MAIN_DICTIONARY);
        mp_locals_set(MAIN_DICTIONARY);
        cell->object = hidden_body(request);
        nlr_pop();
        status = MICROPYTHON_OK;
    } else if (jump.ret_val == NULL) {
        status = MICROPYTHON_ABORT;
    } else {
        // Only this frame holds the exception, and the collector does not read it. Allocate nothing until the
        // cell holds the exception.
        mp_obj_t exception = MP_OBJ_FROM_PTR(jump.ret_val);
        status = exception_status(exception);
        if (status == MICROPYTHON_MEMORY) {
            move_place(cell, exception);
        } else {
            cell->object = exception;
        }
    }

    // The outer call does not know the place that the collector reached during this one.
    micropython_clear_stack();
    micropython_state.lowest = lowest;
    mp_globals_set(globals);
    mp_locals_set(locals);
    MP_STATE_THREAD(gc_lock_depth) = lock_depth;
    nlr_set_abort(outer_abort);
    #if defined(__wasm__)
    micropython_state.activation = activation;
    #endif
    if (outer_abort == NULL) {
        micropython_state.aborting = false;
        micropython_state.keyboard_interrupt = false;
        #if MICROPY_ENABLE_EXTERNAL_IMPORT || MICROPYTHON_FEATURE_FILES
        micropython_close_file();
        #endif
    }
    micropython_state.running = false;

    if (cell->object == MP_OBJ_NULL) {
        micropython_release(cell);
    } else {
        *result = cell;
    }
    return status;
}

void micropython_release(micropython_cell_t *cell) {
    if (cell->previous == NULL) {
        MP_STATE_VM(micropython_cells) = cell->next;
    } else {
        cell->previous->next = cell->next;
    }
    if (cell->next != NULL) {
        cell->next->previous = cell->previous;
    }
    m_del_obj(micropython_cell_t, cell);
}

// Start and stop.

static void set_stack(void *stack_top, size_t stack_limit) {
    #if defined(__wasm__)
    stack_limit = MIN(stack_limit, MICROPYTHON_STACK_MAXIMUM);
    #endif
    // The collector reads complete words below this address.
    MP_STATE_THREAD(stack_top) = (char *)((uintptr_t)stack_top & ~(sizeof(void *) - 1));
    MP_STATE_THREAD(stack_limit) = stack_limit > MICROPY_STACK_CHECK_MARGIN ? stack_limit - MICROPY_STACK_CHECK_MARGIN : 0;
}

static mp_obj_t start_body(const request_t *request) {
    (void)request;
    mp_init();
    return MP_OBJ_NULL;
}

// The collector needs one byte of its table, one byte after it, and four aligned blocks. On
// WebAssembly, the stamps take 1/8 of the heap first.
#if defined(__wasm__)
#define MINIMUM_HEAP (7 * MICROPY_BYTES_PER_GC_BLOCK)
#else
#define MINIMUM_HEAP (6 * MICROPY_BYTES_PER_GC_BLOCK)
#endif

int32_t micropython_start(void *heap, size_t length, void *stack_top, size_t stack_limit) {
    micropython_stop();
    #if defined(__wasm__)
    // An overflow of a stack below the static data is a trap. Another stack overwrites the data.
    if ((uintptr_t)stack_top > (uintptr_t)&micropython_state) {
        return MICROPYTHON_STACK;
    }
    #endif
    if (length < MINIMUM_HEAP) {
        return MICROPYTHON_MEMORY;
    }
    set_stack(stack_top, stack_limit);
    #if MICROPY_PY_BUILTINS_STR_SPLITLINES && MICROPY_PY_BUILTINS_BYTEARRAY
    // UPSTREAM(#19): `bytearray.splitlines` can read one byte after the array. This
    // byte must be in the memory of the program when the array is at the end of the heap.
    length--;
    #endif
    #if defined(__wasm__)
    heap = micropython_collector_start(heap, &length);
    #endif
    gc_init(heap, (uint8_t *)heap + length);
    #if MICROPYTHON_FEATURE_COLLECT_ALWAYS
    MP_STATE_MEM(gc_alloc_threshold) = 0;
    #endif
    micropython_cell_t *result;
    int32_t status = protect(start_body, NULL, &result);
    if (status != MICROPYTHON_OK) {
        micropython_stop();
    }
    return status;
}

void micropython_stop(void) {
    memset(&mp_state_ctx, 0, sizeof(mp_state_ctx));
    memset(&micropython_state, 0, sizeof(micropython_state));
    #if MICROPY_PY_RANDOM
    micropython_random_reset();
    #endif
}

void micropython_enter(const micropython_functions_t *functions, void *host, void *stack_top, size_t stack_limit, uint32_t poll_interval, uint32_t sleep_interval) {
    micropython_state.functions = functions;
    micropython_state.host = host;
    #if MICROPYTHON_FEATURE_FILES || MICROPYTHON_FEATURE_SOCKET
    micropython_state.run++;
    #endif
    micropython_state.poll_interval = poll_interval;
    micropython_state.poll_count = 0;
    #if MICROPY_PY_TIME
    // With 0, a host without a clock does not end a sleep.
    micropython_state.sleep_interval = MAX(sleep_interval, 1);
    #else
    (void)sleep_interval;
    #endif
    // The lost call stopped at any place, for example while a dictionary grows. Its jump points and
    // its open file also stay. Only `micropython_start` ends this state.
    // On WebAssembly, JavaScript can also catch an error of the engine, for example `RangeError` for
    // a full stack, and call again. The error can stop the C code at each call of a function.
    micropython_state.interrupted = micropython_state.entered;
    micropython_state.entered = true;
    micropython_state.aborting &= !micropython_state.interrupted;
    // With a limit of 0, `protect` refuses each call.
    set_stack(stack_top, micropython_state.interrupted ? 0 : stack_limit);
    #if defined(__wasm__)
    // Old addresses here can keep garbage alive. `webassembly.c` has the reason.
    micropython_state.lowest = MP_STATE_THREAD(stack_top) - MP_STATE_THREAD(stack_limit);
    micropython_clear_stack();
    #endif
}

void micropython_leave(void) {
    micropython_state.entered = micropython_state.interrupted;
    #if defined(__wasm__)
    // Rust can leave during an unwind that an error of the engine causes. The C code did not end then.
    micropython_state.entered |= micropython_state.running || micropython_state.activation != &micropython_state.program;
    #endif
    MP_STATE_VM(micropython_cells) = NULL;
    // This keeps no garbage alive until the next interrupt.
    MP_STATE_VM(micropython_keyboard_interrupt).traceback_data = NULL;
    // A later call without `micropython_enter` returns STACK.
    set_stack(NULL, 0);
}

// Run a script.

// The parser has no safe point, so a collection before it makes the memory free that it needs.
#if defined(__wasm__)
#define PREPARE_PARSER() micropython_state.collection_necessary = true
#else
#define PREPARE_PARSER()
#endif

// `mp_parse_compile_execute` keeps the addresses of the lexer and of the syntax tree on the stack
// while the script runs. Their memory is free, so an object of the script can get such an address.
// The collector then keeps this object until the script ends. Here, `compile` returns before the
// script runs, and `clear_stack` removes the words that it left.
static MP_NOINLINE mp_obj_t compile(mp_lexer_t *lexer, mp_parse_input_kind_t kind) {
    qstr source_name = lexer->source_name;
    mp_parse_tree_t tree = mp_parse(lexer, kind);
    return mp_compile(&tree, source_name, MICROPYTHON_FEATURE_INTERACTIVE && kind == MP_PARSE_SINGLE_INPUT);
}

static mp_obj_t execute(mp_lexer_t *lexer, mp_parse_input_kind_t kind) {
    mp_obj_t function = compile(lexer, kind);
    clear_next_frames();
    return mp_call_function_0(function);
}

static mp_obj_t run_source_body(const request_t *request) {
    mp_lexer_t *lexer = mp_lexer_new_from_str_len(MP_QSTR__lt_string_gt_, request->data, request->length, 0);
    return execute(lexer, request->kind);
}

int32_t micropython_run_source(const uint8_t *source, size_t length, bool evaluate, micropython_cell_t **result) {
    request_t request = { .data = source, .length = length, .kind = evaluate ? MP_PARSE_EVAL_INPUT : MP_PARSE_FILE_INPUT, .runs_code = true };
    PREPARE_PARSER();
    return protect(run_source_body, &request, result);
}

#if MICROPYTHON_FEATURE_INTERACTIVE

static mp_obj_t needs_more_lines_body(const request_t *request) {
    // `mp_repl_continue_with_input` needs a zero byte at the end. It must not stop at a zero byte of
    // the text: after `"""`, it would then ask for more lines without end.
    const char *source = request->data;
    char *text = m_new(char, request->length + 1);
    for (size_t i = 0; i < request->length; i++) {
        text[i] = source[i] == '\0' ? ' ' : source[i];
    }
    text[request->length] = '\0';
    bool more = mp_repl_continue_with_input(text);
    m_del(char, text, request->length + 1);
    return more ? mp_const_true : MP_OBJ_NULL;
}

int32_t micropython_needs_more_lines(const uint8_t *source, size_t length, micropython_cell_t **result) {
    request_t request = { .data = source, .length = length };
    PREPARE_PARSER();
    return protect(needs_more_lines_body, &request, result);
}

// The parser refuses an empty text. A prompt gets one for an empty line.
static mp_obj_t run_statement_body(const request_t *request) {
    return request->length == 0 ? MP_OBJ_NULL : run_source_body(request);
}

int32_t micropython_run_statement(const uint8_t *source, size_t length, micropython_cell_t **result) {
    request_t request = { .data = source, .length = length, .kind = MP_PARSE_SINGLE_INPUT, .runs_code = true };
    PREPARE_PARSER();
    return protect(run_statement_body, &request, result);
}

#endif

#if MICROPY_ENABLE_EXTERNAL_IMPORT

#if MICROPY_PY_SYS

static void set_path_and_arguments(const request_t *request) {
    // The directory of "name" is "", and the directory of "/name" is "/".
    const char *path = request->data;
    size_t length = request->length;
    while (length > 0 && path[length - 1] != '/') {
        length--;
    }
    if (length > 1) {
        length--;
    }
    mp_obj_t directory = mp_obj_new_str(path, length);
    // The previous script can have put any object here.
    if (mp_obj_is_exact_type(mp_sys_path, &mp_type_list) && ((mp_obj_list_t *)MP_OBJ_TO_PTR(mp_sys_path))->len > 0) {
        mp_obj_list_store(mp_sys_path, MP_OBJ_NEW_SMALL_INT(0), directory);
    } else {
        mp_sys_path = mp_obj_new_list(1, &directory);
    }

    mp_obj_list_init(MP_OBJ_TO_PTR(mp_sys_argv), 0);
    mp_obj_list_append(mp_sys_argv, mp_obj_new_str(path, request->length));
    if (request->value != NULL) {
        size_t count;
        mp_obj_t *items;
        mp_obj_get_array(request->value->object, &count, &items);
        for (size_t i = 0; i < count; i++) {
            mp_obj_list_append(mp_sys_argv, items[i]);
        }
    }
}

#endif

static mp_obj_t run_file_body(const request_t *request) {
    #if MICROPY_PY_SYS
    set_path_and_arguments(request);
    #endif
    mp_lexer_t *lexer = mp_lexer_new_from_file(qstr_from_strn(request->data, request->length));
    return execute(lexer, MP_PARSE_FILE_INPUT);
}

int32_t micropython_run_file(const uint8_t *path, size_t length, const micropython_cell_t *arguments, micropython_cell_t **result) {
    request_t request = { .data = path, .length = length, .value = arguments, .runs_code = true };
    PREPARE_PARSER();
    return protect(run_file_body, &request, result);
}

#endif

static mp_obj_t get_global_body(const request_t *request) {
    mp_map_elem_t *element = mp_map_lookup(&MAIN_DICTIONARY->map, mp_obj_new_str(request->data, request->length), MP_MAP_LOOKUP);
    return element == NULL ? MP_OBJ_NULL : element->value;
}

int32_t micropython_get_global(const uint8_t *name, size_t length, micropython_cell_t **result) {
    request_t request = { .data = name, .length = length };
    return protect(get_global_body, &request, result);
}

static mp_obj_t set_global_body(const request_t *request) {
    mp_store_global(qstr_from_strn(request->data, request->length), request->value->object);
    return MP_OBJ_NULL;
}

int32_t micropython_set_global(const uint8_t *name, size_t length, const micropython_cell_t *value, micropython_cell_t **result) {
    request_t request = { .data = name, .length = length, .value = value };
    return protect(set_global_body, &request, result);
}

// Functions and modules in Rust.

typedef struct {
    mp_obj_base_t base;
    // A function or a table.
    const void *pointer;
} rust_object_t;

static mp_obj_t new_rust_object(const mp_obj_type_t *type, const void *pointer) {
    rust_object_t *object = mp_obj_malloc(rust_object_t, type);
    object->pointer = pointer;
    return MP_OBJ_FROM_PTR(object);
}

// The Rust code can suspend its coroutine, and the program can then start another call of the interface. If
// that call has not ended when the coroutine continues, the state is that of the other call: a jump would go
// to its frames. No correct jump is possible. This test is sufficient, because each other function of the
// host runs with `running` = true, and no call can start then.
static void continue_script(nlr_buf_t *jump, uint8_t running) {
    if (MP_STATE_THREAD(nlr_top) != jump || micropython_state.running != running) {
        __builtin_trap();
    }
    micropython_state.running = true;
}

// The start and the end of a call of a Rust function, which can call the interface.
#if defined(__wasm__)
#define START_CALL() micropython_activation_t activation; micropython_activate(&activation); micropython_state.running = false
#define END_CALL() continue_script(jump, false); micropython_deactivate()
#else
#define START_CALL() micropython_state.running = false
#define END_CALL() continue_script(jump, false)
#endif

// The Rust function has returned, so a jump is possible.
static mp_obj_t finish_call(int32_t status, micropython_cell_t *result) {
    mp_obj_t object = MP_OBJ_NULL;
    if (result != NULL) {
        object = result->object;
        micropython_release(result);
    }
    // Rust cannot stop an abort: only the outermost entry ends it.
    if (micropython_state.aborting || status == MICROPYTHON_ABORT) {
        micropython_abort();
    }
    switch (status) {
        case MICROPYTHON_OK:
            return object;
        case MICROPYTHON_EXCEPTION:
        case MICROPYTHON_EXIT:
            nlr_raise(mp_make_raise_obj(object));
        case MICROPYTHON_STACK:
            mp_raise_recursion_depth();
        default:
            mp_raise_type(&mp_type_MemoryError);
    }
}

static mp_obj_t function_call(mp_obj_t self, size_t count, size_t keyword_count, const mp_obj_t *arguments) {
    mp_arg_check_num(count, keyword_count, 0, MP_OBJ_FUN_ARGS_MAX, false);
    const rust_object_t *function = MP_OBJ_TO_PTR(self);
    micropython_cell_t *result = NULL;
    nlr_buf_t *jump = MP_STATE_THREAD(nlr_top);
    START_CALL();
    int32_t status = micropython_state.functions->call(function->pointer, arguments, count, &result);
    END_CALL();
    // `micropython_argument` uses an address inside the array.
    micropython_keep_alive(arguments);
    mp_obj_t object = finish_call(status, result);
    return object == MP_OBJ_NULL ? mp_const_none : object;
}

static MP_DEFINE_CONST_OBJ_TYPE(function_type, MP_QSTR_function, MP_TYPE_FLAG_NONE, call, function_call);

// Find a name in a table of the program. The result is MP_OBJ_NULL if the name does not exist.
// Without `always_inline`, a program without classes pays for this function.
static inline __attribute__((always_inline)) mp_obj_t find_in_table(micropython_lookup_t lookup, const void *table, qstr name) {
    size_t length;
    const byte *text = qstr_data(name, &length);
    micropython_cell_t *result = NULL;
    nlr_buf_t *jump = MP_STATE_THREAD(nlr_top);
    START_CALL();
    int32_t status = lookup(table, text, length, &result);
    END_CALL();
    return finish_call(status, result);
}

// `__getattr__` of a module.
static mp_obj_t table_call(mp_obj_t self, size_t count, size_t keyword_count, const mp_obj_t *arguments) {
    mp_arg_check_num(count, keyword_count, 1, 1, false);
    qstr name = mp_obj_str_get_qstr(arguments[0]);
    const rust_object_t *table = MP_OBJ_TO_PTR(self);
    mp_obj_t object = find_in_table(micropython_state.functions->lookup, table->pointer, name);
    if (object == MP_OBJ_NULL) {
        mp_raise_msg_varg(&mp_type_AttributeError, MP_ERROR_TEXT("module has no attribute '%q'"), name);
    }
    return object;
}

static MP_DEFINE_CONST_OBJ_TYPE(table_type, MP_QSTR_function, MP_TYPE_FLAG_NONE, call, table_call);

// UPSTREAM(#2): `mp_obj_new_module` adds the name to the loaded modules
// before it allocates the module. If the allocation raises, the name stays with a null value, and
// the next `import` of the name uses the null pointer. This function removes such names. Remove it
// and `micropython_import` when MicroPython adds only a complete module.
void micropython_forget_incomplete_modules(void) {
    mp_map_t *map = &MP_STATE_VM(mp_loaded_modules_dict).map;
    for (size_t i = 0; i < map->alloc; i++) {
        if (mp_map_slot_is_filled(map, i) && map->table[i].value == MP_OBJ_NULL) {
            mp_map_lookup(map, map->table[i].key, MP_MAP_LOOKUP_REMOVE_IF_FOUND);
        }
    }
}

// A module that `import` does not find yet.
static mp_module_context_t *new_module(qstr name) {
    mp_module_context_t *module = mp_obj_malloc(mp_module_context_t, &mp_type_module);
    mp_obj_t globals = mp_obj_new_dict(2);
    module->module.globals = MP_OBJ_TO_PTR(globals);
    mp_obj_dict_store(globals, MP_OBJ_NEW_QSTR(MP_QSTR___name__), MP_OBJ_NEW_QSTR(name));
    return module;
}

// A module whose names come from a table of the program. Each step can raise, so `import` finds the
// module only when it is complete.
static mp_obj_t add_module(qstr name, const void *table) {
    mp_module_context_t *module = new_module(name);
    mp_obj_t globals = MP_OBJ_FROM_PTR(module->module.globals);
    mp_obj_dict_store(globals, MP_OBJ_NEW_QSTR(MP_QSTR___getattr__), new_rust_object(&table_type, table));
    mp_obj_dict_store(MP_OBJ_FROM_PTR(&MP_STATE_VM(mp_loaded_modules_dict)), MP_OBJ_NEW_QSTR(name), MP_OBJ_FROM_PTR(module));
    return MP_OBJ_FROM_PTR(module);
}

#if MICROPYTHON_FEATURE_DYNAMIC_MODULES

// The build script gives this name to the calls of `mp_module_get_builtin` in `builtinimport.c`.
// A name that is not a built-in module can be a module of the program.
mp_obj_t micropython_find_module(qstr name, bool extensible) {
    mp_obj_t builtin = mp_module_get_builtin(name, extensible);
    // A file comes before an extensible built-in module, so the host gets no such name.
    if (builtin != MP_OBJ_NULL || extensible || mp_module_get_builtin(name, true) != MP_OBJ_NULL) {
        return builtin;
    }
    #if MICROPY_ENABLE_EXTERNAL_IMPORT && MICROPY_PY_SYS
    // MicroPython does not look in the loaded modules if `sys.path` is empty. A module of the program
    // has a table or bytecode. A module of a file stays hidden.
    mp_map_elem_t *elem = mp_map_lookup(&MP_STATE_VM(mp_loaded_modules_dict).map, MP_OBJ_NEW_QSTR(name), MP_MAP_LOOKUP);
    if (elem != NULL) {
        #if MICROPYTHON_FEATURE_BYTECODE
        // Only the loader of bytecode writes the constants of a module object: a file has them in
        // another object. A script cannot change them. The allocator clears each block.
        _Static_assert(MICROPY_GC_CONSERVATIVE_CLEAR, "the constants of a new module are not NULL");
        if (((mp_module_context_t *)MP_OBJ_TO_PTR(elem->value))->constants.qstr_table != NULL) {
            return elem->value;
        }
        #endif
        mp_map_t *globals = &mp_obj_module_get_globals(elem->value)->map;
        mp_map_elem_t *table = mp_map_lookup(globals, MP_OBJ_NEW_QSTR(MP_QSTR___getattr__), MP_MAP_LOOKUP);
        if (table != NULL && mp_obj_is_type(table->value, &table_type)) {
            return elem->value;
        }
    }
    #endif
    size_t length;
    const byte *text = qstr_data(name, &length);
    const void *data;
    size_t data_length;
    int32_t kind = HOST(module, text, length, &data, &data_length);
    if (kind == MICROPYTHON_MODULE_NONE) {
        return MP_OBJ_NULL;
    }
    #if MICROPYTHON_FEATURE_BYTECODE
    if (kind == MICROPYTHON_MODULE_BYTECODE) {
        mp_module_context_t *module = new_module(name);
        micropython_run_bytecode(module, name, data, data_length);
        return MP_OBJ_FROM_PTR(module);
    }
    #endif
    return add_module(name, data);
}

#if MICROPY_ENABLE_EXTERNAL_IMPORT
// The build script gives this name to the call of `mp_load_method_maybe` in `builtinimport.c`, which
// reads `__path__` of the parent of a dotted name. A module with a table raises `AttributeError` for
// it, and the script must get `ImportError`.
void micropython_load_path(mp_obj_t module, qstr name, mp_obj_t *dest) {
    mp_load_method_protected(module, name, dest, false);
}
#endif

#endif

#if MICROPYTHON_FEATURE_ASYNCIO

// For `asyncio.py`: the number of the outermost operation. A stop ends the operation without the
// `finally` blocks of the script, so the state of `run` alone cannot show that it ended.
static mp_obj_t asyncio_operation(void) {
    return MP_OBJ_NEW_SMALL_INT(micropython_state.operation);
}
static MP_DEFINE_CONST_FUN_OBJ_0(asyncio_operation_object, asyncio_operation);

static const mp_rom_map_elem_t asyncio_globals_table[] = {
    { MP_ROM_QSTR(MP_QSTR___name__), MP_ROM_QSTR(MP_QSTR__asyncio) },
    { MP_ROM_QSTR(MP_QSTR_operation), MP_ROM_PTR(&asyncio_operation_object) },
    // For `asyncio.py`: if the module has streams.
    { MP_ROM_QSTR(MP_QSTR_streams), MP_ROM_INT(MICROPYTHON_FEATURE_SOCKET) },
};
static MP_DEFINE_CONST_DICT(asyncio_globals, asyncio_globals_table);

const mp_obj_module_t micropython_module_asyncio = {
    .base = { &mp_type_module },
    .globals = (mp_obj_dict_t *)&asyncio_globals,
};
MP_REGISTER_MODULE(MP_QSTR__asyncio, micropython_module_asyncio);

#endif

static mp_obj_t new_module_body(const request_t *request) {
    qstr name = qstr_from_strn(request->data, request->length);
    micropython_forget_incomplete_modules();
    if (mp_map_lookup(&MP_STATE_VM(mp_loaded_modules_dict).map, MP_OBJ_NEW_QSTR(name), MP_MAP_LOOKUP) != NULL
        || mp_module_get_builtin(name, false) != MP_OBJ_NULL
        || mp_module_get_builtin(name, true) != MP_OBJ_NULL) {
        mp_raise_ValueError(MP_ERROR_TEXT("module exists"));
    }
    add_module(name, request->value);
    return MP_OBJ_NULL;
}

int32_t micropython_new_module(const uint8_t *name, size_t length, const void *table, micropython_cell_t **result) {
    request_t request = { .data = name, .length = length, .value = table };
    return protect(new_module_body, &request, result);
}

// Objects of the program: a class, which is a table, and a number.

// A script cannot make this type or a subclass of it, because it has no `make_new`.
typedef struct {
    mp_obj_base_t base;
    const void *table;
    size_t number;
    qstr name;
} instance_t;

// The function that finds a name in the table of a class. It is the same for each class. It is not in
// `micropython_functions_t`, so that a program without classes does not contain it.
static micropython_lookup_t class_lookup;

static void instance_print(const mp_print_t *print, mp_obj_t self, mp_print_kind_t kind) {
    (void)kind;
    const instance_t *instance = MP_OBJ_TO_PTR(self);
    mp_printf(print, "<%q>", instance->name);
}

static void instance_attribute(mp_obj_t self, qstr name, mp_obj_t *destination) {
    // To store or to delete, MicroPython puts a value here. If it stays, MicroPython raises `AttributeError`.
    if (destination[0] != MP_OBJ_NULL) {
        return;
    }
    // A function in C, such as `sum`, can call an endless `__next__` with no jump of the bytecode.
    if (name == MP_QSTR___next__) {
        micropython_poll_jump(true);
    }
    const instance_t *instance = MP_OBJ_TO_PTR(self);
    destination[0] = find_in_table(class_lookup, instance->table, name);
    // A function of the class is a method of the object.
    if (destination[0] != MP_OBJ_NULL && mp_obj_is_exact_type(destination[0], &function_type)) {
        destination[1] = self;
    }
}

// The object is its own iterator, so `for` uses the `__next__` of the class.
static mp_obj_t instance_iterate(mp_obj_t self, mp_obj_iter_buf_t *buffer) {
    (void)buffer;
    return self;
}

static MP_DEFINE_CONST_OBJ_TYPE(instance_type, MP_QSTR_object, MP_TYPE_FLAG_NONE,
    print, instance_print, attr, instance_attribute, iter, instance_iterate);

static mp_obj_t new_instance_body(const request_t *request) {
    qstr name = qstr_from_strn(request->data, request->length);
    instance_t *instance = mp_obj_malloc(instance_t, &instance_type);
    instance->table = request->value;
    instance->number = request->integer;
    instance->name = name;
    return MP_OBJ_FROM_PTR(instance);
}

int32_t micropython_new_instance(micropython_lookup_t lookup, const void *table, const uint8_t *name, size_t length, size_t number, micropython_cell_t **result) {
    class_lookup = lookup;
    request_t request = { .data = name, .length = length, .value = table, .integer = number };
    return protect(new_instance_body, &request, result);
}

static mp_obj_t instance_number_body(const request_t *request) {
    mp_obj_t object = request->cell->object;
    const instance_t *instance = MP_OBJ_TO_PTR(object);
    if (!mp_obj_is_exact_type(object, &instance_type) || instance->table != request->value) {
        mp_raise_TypeError(MP_ERROR_TEXT("argument has wrong type"));
    }
    *(size_t *)request->output = instance->number;
    return MP_OBJ_NULL;
}

int32_t micropython_instance_number(const micropython_cell_t *object, const void *table, size_t *number, micropython_cell_t **result) {
    request_t request = { .cell = object, .value = table, .output = number };
    return protect(instance_number_body, &request, result);
}

// Make objects.

static mp_obj_t new_constant_body(const request_t *request) {
    return request->kind == MICROPYTHON_NONE ? mp_const_none : mp_obj_new_bool(request->kind == MICROPYTHON_TRUE);
}

int32_t micropython_new_constant(int32_t constant, micropython_cell_t **result) {
    request_t request = { .kind = constant };
    return protect(new_constant_body, &request, result);
}

static mp_obj_t new_integer_body(const request_t *request) {
    mp_int_t value = request->integer;
    if (value == request->integer) {
        return mp_obj_new_int(value);
    }
    return mp_obj_new_int_from_ll(request->integer);
}

int32_t micropython_new_integer(int64_t value, micropython_cell_t **result) {
    request_t request = { .integer = value };
    return protect(new_integer_body, &request, result);
}

static mp_obj_t new_string_body(const request_t *request) {
    return mp_obj_new_str(request->data, request->length);
}

int32_t micropython_new_string(const uint8_t *data, size_t length, micropython_cell_t **result) {
    request_t request = { .data = data, .length = length };
    return protect(new_string_body, &request, result);
}

static mp_obj_t new_bytes_body(const request_t *request) {
    return mp_obj_new_bytes(request->data, request->length);
}

int32_t micropython_new_bytes(const uint8_t *data, size_t length, micropython_cell_t **result) {
    request_t request = { .data = data, .length = length };
    return protect(new_bytes_body, &request, result);
}

static mp_obj_t new_collection_body(const request_t *request) {
    return request->kind == MICROPYTHON_LIST ? mp_obj_new_list(0, NULL) : mp_obj_new_dict(0);
}

int32_t micropython_new_collection(int32_t kind, micropython_cell_t **result) {
    request_t request = { .kind = kind };
    return protect(new_collection_body, &request, result);
}

static mp_obj_t new_tuple_body(const request_t *request) {
    size_t count;
    mp_obj_t *items;
    mp_obj_get_array(request->cell->object, &count, &items);
    return mp_obj_new_tuple(count, items);
}

int32_t micropython_new_tuple(const micropython_cell_t *items, micropython_cell_t **result) {
    request_t request = { .cell = items };
    return protect(new_tuple_body, &request, result);
}

static mp_obj_t new_function_body(const request_t *request) {
    return new_rust_object(&function_type, request->data);
}

int32_t micropython_new_function(const void *function, micropython_cell_t **result) {
    request_t request = { .data = function };
    return protect(new_function_body, &request, result);
}

static const mp_obj_type_t *const exception_types[] = {
    [MICROPYTHON_BASE_EXCEPTION] = &mp_type_BaseException,
    [MICROPYTHON_ATTRIBUTE_ERROR] = &mp_type_AttributeError,
    [MICROPYTHON_IMPORT_ERROR] = &mp_type_ImportError,
    [MICROPYTHON_INDEX_ERROR] = &mp_type_IndexError,
    [MICROPYTHON_KEY_ERROR] = &mp_type_KeyError,
    [MICROPYTHON_NAME_ERROR] = &mp_type_NameError,
    [MICROPYTHON_NOT_IMPLEMENTED_ERROR] = &mp_type_NotImplementedError,
    [MICROPYTHON_OS_ERROR] = &mp_type_OSError,
    [MICROPYTHON_OVERFLOW_ERROR] = &mp_type_OverflowError,
    [MICROPYTHON_RUNTIME_ERROR] = &mp_type_RuntimeError,
    [MICROPYTHON_SYNTAX_ERROR] = &mp_type_SyntaxError,
    [MICROPYTHON_TYPE_ERROR] = &mp_type_TypeError,
    [MICROPYTHON_VALUE_ERROR] = &mp_type_ValueError,
    [MICROPYTHON_STOP_ITERATION] = &mp_type_StopIteration,
};

static mp_obj_t new_exception_body(const request_t *request) {
    mp_obj_t message = mp_obj_new_str(request->data, request->length);
    return mp_obj_new_exception_arg1(exception_types[request->kind], message);
}

int32_t micropython_new_exception(int32_t kind, const uint8_t *message, size_t length, micropython_cell_t **result) {
    request_t request = { .kind = kind, .data = message, .length = length };
    return protect(new_exception_body, &request, result);
}

static mp_obj_t copy_body(const request_t *request) {
    return *(const mp_obj_t *)request->data;
}

int32_t micropython_copy(const micropython_cell_t *cell, micropython_cell_t **result) {
    request_t request = { .data = &cell->object };
    return protect(copy_body, &request, result);
}

int32_t micropython_argument(const void *arguments, size_t index, micropython_cell_t **result) {
    request_t request = { .data = (const mp_obj_t *)arguments + index };
    return protect(copy_body, &request, result);
}

// Read objects.

int32_t micropython_constant(const micropython_cell_t *cell) {
    if (cell->object == mp_const_none) {
        return MICROPYTHON_NONE;
    }
    if (cell->object == mp_const_false) {
        return MICROPYTHON_FALSE;
    }
    return cell->object == mp_const_true ? MICROPYTHON_TRUE : -1;
}

bool micropython_is_kind(const micropython_cell_t *cell, int32_t kind) {
    return mp_obj_is_subclass_fast(MP_OBJ_FROM_PTR(mp_obj_get_type(cell->object)), MP_OBJ_FROM_PTR(exception_types[kind]));
}

const uint8_t *micropython_string(const micropython_cell_t *cell, bool bytes, size_t *length) {
    if (!(bytes ? mp_obj_is_exact_type(cell->object, &mp_type_bytes) : mp_obj_is_str(cell->object))) {
        return NULL;
    }
    return (const uint8_t *)mp_obj_str_get_data(cell->object, length);
}

const uint8_t *micropython_type_name(const micropython_cell_t *cell, size_t *length) {
    return qstr_data(mp_obj_get_type(cell->object)->name, length);
}

const uint8_t *micropython_place_name(const micropython_cell_t *place, bool function, size_t *length) {
    qstr name = function ? place->names >> NAME_BITS : place->names & NAME_MASK;
    return name == MP_QSTRnull ? NULL : qstr_data(name, length);
}

size_t micropython_place_line(const micropython_cell_t *place) {
    return place->line;
}

static mp_obj_t get_integer_body(const request_t *request) {
    mp_obj_t object = request->cell->object;
    int64_t *value = request->output;
    if (mp_obj_is_small_int(object)) {
        *value = MP_OBJ_SMALL_INT_VALUE(object);
        return MP_OBJ_NULL;
    }
    #if MICROPY_LONGINT_IMPL != MICROPY_LONGINT_IMPL_NONE
    if (mp_obj_is_exact_type(object, &mp_type_int)) {
        // This function writes before it raises.
        int64_t converted;
        mp_obj_int_to_bytes(object, sizeof(converted), (byte *)&converted, MP_ENDIANNESS_BIG, true, true);
        *value = converted;
        return MP_OBJ_NULL;
    }
    #endif
    mp_raise_TypeError_int_conversion(object);
}

int32_t micropython_get_integer(const micropython_cell_t *cell, int64_t *value, micropython_cell_t **result) {
    request_t request = { .cell = cell, .output = value };
    return protect(get_integer_body, &request, result);
}

#if MICROPY_PY_BUILTINS_FLOAT

static mp_obj_t new_float_body(const request_t *request) {
    return mp_obj_new_float(*(const float *)request->data);
}

int32_t micropython_new_float(float value, micropython_cell_t **result) {
    request_t request = { .data = &value };
    return protect(new_float_body, &request, result);
}

static mp_obj_t get_float_body(const request_t *request) {
    *(float *)request->output = mp_obj_get_float(request->cell->object);
    return MP_OBJ_NULL;
}

int32_t micropython_get_float(const micropython_cell_t *cell, float *value, micropython_cell_t **result) {
    request_t request = { .cell = cell, .output = value };
    return protect(get_float_body, &request, result);
}

#endif

static mp_obj_t length_body(const request_t *request) {
    // `__len__` can return any object.
    mp_int_t length = mp_obj_get_int(mp_obj_len(request->cell->object));
    if (length < 0) {
        mp_raise_ValueError(MP_ERROR_TEXT("negative length"));
    }
    *(size_t *)request->output = length;
    return MP_OBJ_NULL;
}

int32_t micropython_length(const micropython_cell_t *cell, size_t *length, micropython_cell_t **result) {
    request_t request = { .cell = cell, .output = length };
    return protect(length_body, &request, result);
}

// Use objects.

static mp_obj_t call_body(const request_t *request) {
    size_t count = 0;
    mp_obj_t *items = NULL;
    mp_obj_t arguments = MP_OBJ_NULL;
    if (request->value != NULL) {
        arguments = request->value->object;
        // Python can change a list during the call, and then the items move.
        if (!mp_obj_is_exact_type(arguments, &mp_type_tuple)) {
            arguments = new_tuple_body(&(request_t) { .cell = request->value });
        }
        mp_obj_tuple_get(arguments, &count, &items);
    }
    mp_obj_t result = mp_call_function_n_kw(request->cell->object, count, 0, items);
    // `items` is an address inside the tuple.
    micropython_keep_alive(MP_OBJ_TO_PTR(arguments));
    return result;
}

int32_t micropython_call(const micropython_cell_t *function, const micropython_cell_t *arguments, micropython_cell_t **result) {
    request_t request = { .cell = function, .value = arguments, .runs_code = true };
    return protect(call_body, &request, result);
}

static mp_obj_t append_body(const request_t *request) {
    mp_obj_list_append(request->cell->object, request->value->object);
    return MP_OBJ_NULL;
}

int32_t micropython_append(const micropython_cell_t *list, const micropython_cell_t *value, micropython_cell_t **result) {
    request_t request = { .cell = list, .value = value };
    return protect(append_body, &request, result);
}

static mp_obj_t get_attribute_body(const request_t *request) {
    return mp_load_attr(request->cell->object, qstr_from_strn(request->data, request->length));
}

int32_t micropython_get_attribute(const micropython_cell_t *cell, const uint8_t *name, size_t length, micropython_cell_t **result) {
    request_t request = { .cell = cell, .data = name, .length = length };
    return protect(get_attribute_body, &request, result);
}

static mp_obj_t get_item_body(const request_t *request) {
    return mp_obj_subscr(request->cell->object, request->key->object, MP_OBJ_SENTINEL);
}

int32_t micropython_get_item(const micropython_cell_t *cell, const micropython_cell_t *key, micropython_cell_t **result) {
    request_t request = { .cell = cell, .key = key };
    return protect(get_item_body, &request, result);
}

static mp_obj_t set_item_body(const request_t *request) {
    mp_obj_subscr(request->cell->object, request->key->object, request->value->object);
    return MP_OBJ_NULL;
}

int32_t micropython_set_item(const micropython_cell_t *cell, const micropython_cell_t *key, const micropython_cell_t *value, micropython_cell_t **result) {
    request_t request = { .cell = cell, .key = key, .value = value };
    return protect(set_item_body, &request, result);
}

static mp_obj_t iterate_body(const request_t *request) {
    return mp_getiter(request->cell->object, NULL);
}

int32_t micropython_iterate(const micropython_cell_t *cell, micropython_cell_t **result) {
    request_t request = { .cell = cell };
    return protect(iterate_body, &request, result);
}

static mp_obj_t next_body(const request_t *request) {
    mp_obj_t object = mp_iternext(request->cell->object);
    return object == MP_OBJ_STOP_ITERATION ? MP_OBJ_NULL : object;
}

int32_t micropython_next(const micropython_cell_t *iterator, micropython_cell_t **result) {
    request_t request = { .cell = iterator };
    return protect(next_body, &request, result);
}

static void print_text(void *data, const char *text, size_t length) {
    const request_t *request = data;
    nlr_buf_t *jump = MP_STATE_THREAD(nlr_top);
    micropython_state.running = FORMATTING;
    bool success = request->write(request->output, (const uint8_t *)text, length);
    continue_script(jump, FORMATTING);
    if (!success) {
        mp_raise_OSError(MP_EIO);
    }
}

static mp_obj_t print_body(const request_t *request) {
    static const uint8_t kinds[] = {
        [MICROPYTHON_PRINT_STRING] = PRINT_STR,
        [MICROPYTHON_PRINT_REPRESENTATION] = PRINT_REPR,
        [MICROPYTHON_PRINT_EXCEPTION] = PRINT_EXC,
    };
    const mp_print_t print = { (void *)request, print_text };
    if (request->kind == MICROPYTHON_PRINT_TRACEBACK) {
        mp_obj_print_exception(&print, request->cell->object);
    } else {
        mp_obj_print_helper(&print, request->cell->object, kinds[request->kind]);
    }
    return MP_OBJ_NULL;
}

bool micropython_write_output(const uint8_t *text, size_t length) {
    uint8_t running = micropython_state.running;
    if (running == true || mp_cstack_usage() >= MP_STATE_THREAD(stack_limit)) {
        return false;
    }
    micropython_state.running = true;
    micropython_state.functions->write(micropython_state.host, text, length);
    micropython_state.running = running;
    return true;
}

int32_t micropython_print(const micropython_cell_t *cell, int32_t kind, bool (*write)(void *context, const uint8_t *text, size_t length), void *context, micropython_cell_t **result) {
    request_t request = { .cell = cell, .kind = kind, .write = write, .output = context };
    return protect(print_body, &request, result);
}
