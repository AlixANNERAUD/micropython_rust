// `re`: `extmod/modre.c` of MicroPython, with corrections. The build script does not compile
// `extmod/modre.c` by itself.
#include <string.h>

#include "py/cstack.h"
#include "py/objstr.h"
#include "py/runtime.h"
#include "state.h"

#if MICROPY_PY_RE

// The matcher calls this function at each choice. A short pattern can need hours, so `poll` must run,
// and it can stop the search or raise `KeyboardInterrupt`.
static void check_step(void) {
    #if defined(__wasm__)
    // Each level uses little of the stack in linear memory, and more of the stack of the engine. See
    // `MICROPYTHON_STACK_MAXIMUM`. The check counts the used stack twice.
    micropython_check_stack(mp_cstack_usage());
    #else
    mp_cstack_check();
    #endif
    micropython_poll_jump(true);
}
// `modre.c` gives this name to the matcher.
#define mp_cstack_check() check_step()

// UPSTREAM(#112): for a pattern that ends in a range, such as `[a-`, the compiler reads after the end
// of the text. After a second zero, it finds the error. The macro changes the call in `modre.c`, whose
// argument is `re_str`, and not the prototype and the definition, whose argument starts with `const`.
int re1_5_sizecode(const char *re);
static int size_of_code(const char *pattern) {
    size_t length = strlen(pattern);
    char *copy = m_new(char, length + 2);
    memcpy(copy, pattern, length);
    copy[length] = copy[length + 1] = '\0';
    int size = re1_5_sizecode(copy);
    m_del(char, copy, length + 2);
    return size;
}
#define re1_5_sizecode(text) MICROPYTHON_SIZE_##text)
#define MICROPYTHON_SIZE_re_str size_of_code(re_str
#define MICROPYTHON_SIZE_const re1_5_sizecode(const

// UPSTREAM(#113): `sub` gives its function a match object in the memory of the C stack. A script that keeps
// the object then reads this memory after the end of `sub`. The function gets a copy here.
//
// `sub` also keeps only addresses inside the compiled pattern and inside the text that the function
// returns. The collector does not see them, and frees both. The two places before the memory of the
// match object hold the objects for the collector.
static void *hold_pattern(void *memory, const void *pattern) {
    const void *volatile *held = memory;
    held[0] = pattern;
    held[1] = NULL;
    return (void *)(held + 2);
}
#undef mp_local_alloc
#define mp_local_alloc(size) hold_pattern(alloca(2 * sizeof(void *) + (size)), self)

// `match` and `search` compile a text, allocate the match object, and then need only an address inside the
// compiled pattern. This keeps the pattern during the allocation.
static void *allocate_match(size_t size, const void *pattern) {
    void *memory = m_malloc(size);
    micropython_keep_alive(pattern);
    return memory;
}
#undef m_new_obj_var
#define m_new_obj_var(type, field, item, count) \
    ((type *)allocate_match(offsetof(type, field) + sizeof(item) * (count), self))

static mp_obj_t call_with_copy(mp_obj_t function, void *match, size_t size) {
    void *copy = m_malloc(size);
    memcpy(copy, match, size);
    mp_obj_t text = mp_call_function_1(function, MP_OBJ_FROM_PTR(copy));
    ((const void *volatile *)match)[-1] = MP_OBJ_TO_PTR(text);
    return text;
}
#define mp_call_function_1(function, object) \
    call_with_copy(function, match, sizeof(mp_obj_match_t) + caps_num * sizeof(char *))

// UPSTREAM(#115): `sub` can cut a character, or put `bytes` in a `str`, and does not check its result. This
// function checks the text.
#define mp_obj_new_str_from_utf8_vstr mp_obj_new_str_from_vstr

#include "extmod/modre.c"

#endif
