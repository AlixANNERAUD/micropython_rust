// The non-local jumps for WebAssembly.
#if defined(__wasm__)

#include "state.h"

// Clang calls these functions in the place of `setjmp` and `longjmp`.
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
