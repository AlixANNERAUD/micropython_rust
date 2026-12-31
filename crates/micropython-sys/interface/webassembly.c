// The garbage collector and the non-local jumps for WebAssembly.
//
// The problem: the local variables of a WebAssembly function are not in linear memory. The collector
// cannot see an object that only a suspended C function holds, for example the list that `sorted`
// makes while it calls the key function.
//
// The design has two parts. `mise run test-access` checks them.
//
// 1. A collection runs only at a safe point: a jump of the bytecode, the start of an entry from
//    Rust, and the end of an activation. An activation is a call of the virtual machine or of a Rust
//    function. When the allocator asks for a collection, the next safe point does it.
// 2. Each block has a stamp, which increases when an activation starts. A collection keeps each
//    block that is older than the innermost activation. It frees only younger blocks.
//
// Why no live object is freed. At a safe point, these places can hold the only pointer to a block:
//
// - A local variable of a C function that waits for an inner activation, or a value that the
//   function calculated from it, such as an address inside a block. The function calculated all of
//   them before that activation started, so the block is older than it. Part 2 keeps the block.
// - An object that code of the innermost activation changed. It is in linear memory: in a block that
//   a root or part 2 keeps, or in the frame of a C function that waits for this activation. The
//   collection reads all of them.
// - The innermost activation, if it is a call of the virtual machine. Its values are in its
//   `code_state`, which is on the stack or in a block that is older than the activation. At a jump
//   of the bytecode, the local variables of the virtual machine hold no other object.
// - The innermost activation, if it is a call of a Rust function, or no activation. Rust holds only
//   cells, which are roots, and the arguments of the function, which are older.
// - The end of an activation. Its result is in `code_state` or in a cell.
//
// Why garbage does not stay. The compiler reserves words in the frames that no function writes
// (`-fstack-protector-all` adds many). Such a word keeps an old address. If the frame is at the same
// place in each call, the object at this address stays forever, with all objects that it refers to.
// The collection thus reads no frame below the innermost activation, and neither the frame of the
// outermost `protect` nor the frames of the program above it. `micropython_enter` clears the stack that
// is not in use. `protect`, `execute` after the compilation, and the virtual machine after a caught
// exception clear the place of the next frames.
//
// An ordinary exception does not leave an activation: the virtual machine catches each one and
// returns. An abort does, and `protect` then restores the innermost activation.
//
// What this needs from MicroPython. The checks below and `tools/update-micropython.sh --check` find a
// change. Then read the code again:
//
// - `MICROPY_VM_HOOK_LOOP` is only in `py/vm.c`, where the frame is complete and `sp` is in the array
//   of `code_state`. The other hook of the virtual machine is not a safe point: it only calls
//   `micropython_poll_start` and `micropython_clear_stack`.
// - Both hooks can raise `KeyboardInterrupt`. They are after the `nlr_push` of the same call of the
//   virtual machine, which catches it. It thus does not leave the activation. An exception from
//   `mp_execute_bytecode`, before the activation, would skip the end of `fun_bc_call` or of the
//   generator, which restores the globals.
// - `micropython_poll` raises no ordinary exception. It starts an abort, or it records an interrupt. It is
//   not a safe point, because `print` and the parser call it while they hold objects. The functions
//   that wait for the host (`sleep`, `input()`, files, sockets, `random`) raise a recorded interrupt, as each
//   function in C can raise an exception: the innermost activation or `protect` catches it.
// - The exception of an interrupt is a static object, and a root. Its traceback is in the heap.
// - `fun_bc_call` and the generator are the only callers of the virtual machine. After it returns,
//   they read only `code_state->sp`, the result and the first fields of `code_state`.
// - The allocator has 2 bits for each block: 0 is free, 1 is the start of an allocation, 2 is the
//   rest of it, and 3 is a start with a mark. `gc_collect_root` marks only from a start.
// - No function of MicroPython runs a script from the allocator or the collector.
// - The loader of bytecode (`py/persistentcode.c`) holds its objects in local variables only. It calls no
//   Python code and no function of the program, so it has no safe point. The body of the module is a new
//   activation, and all objects of the loader are older.
#if defined(__wasm__)

#include <string.h>

#include "state.h"
#include "py/bc.h"
#include "py/gc.h"
#include "py/mpstate.h"
#include "py/objfun.h"
#include "py/runtime.h"

// Native code and the variants of the virtual machine have other frames. The others run code from the
// collector, or raise an exception from another place.
#if MICROPY_EMIT_MACHINE_CODE || MICROPY_STACKLESS || MICROPY_ENABLE_PYSTACK || MICROPY_PY_SYS_SETTRACE \
    || MICROPY_PY_GENERATOR_PEND_THROW || MICROPY_KBD_EXCEPTION || MICROPY_GC_SPLIT_HEAP \
    || MICROPY_ENABLE_FINALISER || MICROPY_PY_WEAKREF || MICROPY_ENABLE_SCHEDULER || MICROPY_PY_THREAD \
    || MICROPY_PY_MICROPYTHON
#error "The collector for WebAssembly does not support this option. Read the start of this file."
#endif

// The access check of `webassembly/` sets this to 0, and must then find an error.
#ifndef MICROPYTHON_KEEP_OLDER_BLOCKS
#define MICROPYTHON_KEEP_OLDER_BLOCKS (1)
#endif

// After this stamp, all stamps get small numbers again. The access check uses a small value.
#ifndef MICROPYTHON_LAST_STAMP
#define MICROPYTHON_LAST_STAMP (UINT16_MAX)
#endif
// The stack limit is also a limit for the number of activations.
_Static_assert(MICROPYTHON_STACK_MAXIMUM / sizeof(micropython_activation_t) < UINT16_MAX,
    "`renumber` finds no free stamp");

// The build script gives these names to the functions of `py/gc.c`. All other files thus call the
// functions with a stamp.
void *micropython_gc_alloc(size_t size, unsigned int flags);
void *micropython_gc_realloc(void *block, size_t size, bool allow_move);
// The virtual machine, see `MICROPY_WRAP_MP_EXECUTE_BYTECODE`.
mp_vm_return_kind_t micropython_execute(mp_code_state_t *code_state, volatile mp_obj_t inject);

#define STATE micropython_state

// One stamp for each block, at the start of the heap.
void *micropython_collector_start(void *heap, size_t *length) {
    size_t size = *length / MICROPY_BYTES_PER_GC_BLOCK * sizeof(uint16_t);
    STATE.stamps = (uint16_t *)(((uintptr_t)heap + 1) & ~(uintptr_t)1);
    STATE.stamp = 1;
    STATE.activation = &STATE.program;
    memset(STATE.stamps, 0, size);
    *length -= size + 1;
    return (uint8_t *)heap + size + 1;
}

static void *add_stamp(void *block) {
    if (block != NULL) {
        STATE.stamps[((uint8_t *)block - MP_STATE_MEM(area).gc_pool_start) / MICROPY_BYTES_PER_GC_BLOCK] = STATE.stamp;
        STATE.stamp_used = true;
    }
    return block;
}

void *gc_alloc(size_t size, unsigned int flags) {
    return add_stamp(micropython_gc_alloc(size, flags));
}

void *gc_realloc(void *block, size_t size, bool allow_move) {
    void *result = micropython_gc_realloc(block, size, allow_move);
    // A block that did not move keeps its stamp.
    return result == block ? result : add_stamp(result);
}

// The number of activations that started before a block with this stamp.
static uint16_t rank(uint16_t stamp) {
    uint16_t count = 0;
    for (micropython_activation_t *item = STATE.activation; item != NULL; item = item->outer) {
        count += item->first_stamp <= stamp;
    }
    return count;
}

// Only the order of blocks and activations matters. The outermost activation gets 1.
static void renumber(void) {
    for (size_t i = 0; i <= MP_STATE_MEM(area).gc_last_used_block; i++) {
        STATE.stamps[i] = rank(STATE.stamps[i]);
    }
    uint16_t count = rank(UINT16_MAX);
    STATE.stamp = count + 1;
    // The number of the last collection has no meaning now. This value is always safe.
    STATE.kept_stamp = count + 1;
    for (micropython_activation_t *item = STATE.activation; item != NULL; item = item->outer) {
        item->first_stamp = count--;
    }
}

void micropython_activate(micropython_activation_t *activation) {
    // Each block that exists must have a smaller stamp than the new activation.
    if (STATE.stamp_used) {
        if (STATE.stamp >= MICROPYTHON_LAST_STAMP) {
            renumber();
        } else {
            STATE.stamp++;
        }
        STATE.stamp_used = false;
    }
    activation->first_stamp = STATE.stamp;
    activation->outer = STATE.activation;
    activation->waiting = 0;
    activation->collections = STATE.collections;
    activation->allocated = MP_STATE_MEM(gc_alloc_amount);
    STATE.activation = activation;
}

static unsigned int block_kind(size_t block) {
    return MP_STATE_MEM(area).gc_alloc_table_start[block / 4] >> (2 * (block % 4)) & 3;
}

// The result is the number of blocks that it freed.
static size_t collect(void) {
    mp_state_mem_area_t *area = &MP_STATE_MEM(area);
    uint16_t first_stamp = STATE.activation->first_stamp;
    gc_collect_start();
    // The frames of the C functions that wait for the innermost activation, up to the outermost
    // `protect`. The program is above it.
    if (STATE.activation != &STATE.program) {
        void **slot = (void **)STATE.activation;
        if ((char *)slot < STATE.lowest) {
            STATE.lowest = (char *)slot;
        }
        gc_collect_root(slot, (void **)STATE.outermost - slot);
    }
    // The older blocks that nothing in memory refers to.
    size_t kept = 0, before = 0, used = 0;
    bool keep = false;
    for (size_t i = 0; i <= area->gc_last_used_block; i++) {
        unsigned int kind = block_kind(i);
        if (kind == 1) {
            keep = STATE.stamps[i] < first_stamp && MICROPYTHON_KEEP_OLDER_BLOCKS;
            if (keep) {
                void *block = area->gc_pool_start + i * MICROPY_BYTES_PER_GC_BLOCK;
                gc_collect_root(&block, 1);
            }
        } else if (kind != 2) {
            keep = false;
        }
        kept += keep;
        before += kind != 0;
    }
    gc_collect_end();

    for (size_t i = 0; i <= area->gc_last_used_block; i++) {
        used += block_kind(i) != 0;
    }
    size_t total = (area->gc_pool_end - area->gc_pool_start) / MICROPY_BYTES_PER_GC_BLOCK;
    // With an almost full heap, the lower limit prevents a collection for each few blocks.
    STATE.threshold = MAX((total - used) / 4, total / 64);
    STATE.used = used;
    STATE.kept = kept;
    STATE.kept_stamp = first_stamp;
    STATE.collection_necessary = false;
    STATE.collections++;
    return before - used;
}

void micropython_safe_point(void) {
    micropython_activation_t *activation = STATE.activation;
    activation->waiting = 0;
    if (activation->first_stamp == STATE.stamp && !STATE.stamp_used) {
        // All blocks are older than the activation.
        return;
    }
    size_t garbage = MP_STATE_MEM(gc_alloc_amount);
    if (activation->first_stamp < STATE.kept_stamp) {
        // The last collection was in an inner activation. What it kept can be garbage now.
        garbage += STATE.kept;
    }
    if (MICROPYTHON_FEATURE_COLLECT_ALWAYS || STATE.collection_necessary || garbage > STATE.threshold) {
        collect();
    }
}

// The garbage of this activation is older than the next one. A C function can start many activations,
// for example `sorted` with a key function, and only this safe point can free their garbage.
void micropython_deactivate(void) {
    micropython_activation_t *activation = STATE.activation;
    // The new blocks since the start or the last collection.
    size_t allocated = MP_STATE_MEM(gc_alloc_amount);
    if (activation->collections == STATE.collections) {
        allocated -= activation->allocated;
    }
    size_t waiting = activation->outer->waiting + allocated;
    // The work of a collection is in proportion to the used blocks. It must be small compared with the
    // allocations. It can be larger if the outer activation had no safe point for some time: later,
    // each collection also reads the garbage that waits.
    size_t share = MAX(STATE.used / 4, 32);
    if (allocated > 0
        && (MICROPYTHON_FEATURE_COLLECT_ALWAYS || allocated > share || waiting > STATE.threshold
            || (waiting > share && allocated > STATE.used / 2048))) {
        if (collect() < allocated / 2) {
            // Most of the new blocks are results. A collection for each activation would be useless.
            activation->outer->waiting = 0;
        }
    } else {
        activation->outer->waiting = waiting;
    }
    STATE.activation = activation->outer;
}

// The allocator calls this in the middle of an operation.
void gc_collect(void) {
    STATE.collection_necessary = true;
}

// The caller has `code_state` in its frame. In the same frame, the collector would not read it.
MP_NOINLINE mp_vm_return_kind_t mp_execute_bytecode(mp_code_state_t *code_state, volatile mp_obj_t inject) {
    micropython_activation_t activation;
    micropython_activate(&activation);
    mp_vm_return_kind_t kind = micropython_execute(code_state, inject);
    if (kind != MP_VM_RETURN_YIELD) {
        // Only the result is still necessary. The other variables can keep garbage alive.
        const byte *ip = code_state->fun_bc->bytecode;
        MP_BC_PRELUDE_SIG_DECODE(ip);
        mp_obj_t *result = kind == MP_VM_RETURN_NORMAL ? code_state->sp : &code_state->state[0];
        mp_obj_t object = *result;
        memset(code_state->state, 0, n_state * sizeof(mp_obj_t) + n_exc_stack * sizeof(mp_exc_stack_t));
        *result = object;
    }
    micropython_deactivate();
    return kind;
}

// The jumps. Clang calls these functions in the place of `setjmp` and `longjmp`.
typedef struct {
    void *frame;
    uint32_t label;
    struct {
        void *buffer;
        int value;
    } thrown;
} jump_t;
_Static_assert(sizeof(jump_t) <= 4 * sizeof(void *), "`jmp_buf` in `setjmp.h` is too small");

void __wasm_setjmp(jump_t *jump, uint32_t label, void *frame);
uint32_t __wasm_setjmp_test(jump_t *jump, void *frame);
MP_NORETURN void __wasm_longjmp(jump_t *jump, int value);

void __wasm_setjmp(jump_t *jump, uint32_t label, void *frame) {
    jump->frame = frame;
    jump->label = label;
}

uint32_t __wasm_setjmp_test(jump_t *jump, void *frame) {
    return jump->frame == frame ? jump->label : 0;
}

MP_NORETURN void __wasm_longjmp(jump_t *jump, int value) {
    jump->thrown.buffer = jump;
    jump->thrown.value = value;
    // 1 is the tag `__c_longjmp`.
    __builtin_wasm_throw(1, &jump->thrown);
}

// `-fstack-protector-all` needs these.
uintptr_t __stack_chk_guard = 0x5ca1ab1e;
MP_NORETURN void __stack_chk_fail(void);
MP_NORETURN void __stack_chk_fail(void) {
    __builtin_trap();
}

#endif
