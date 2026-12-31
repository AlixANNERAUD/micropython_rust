// The build script includes this header before `objstr.c`.
//
// UPSTREAM(size-wrap): `join` and `replace` add lengths with no check. On a 32-bit target, the sum
// can wrap with less than 1 MB of text. Both then copy all the text into a small buffer. Remove this
// header when `str_join` and `str_replace` check the sum.
#ifndef MICROPYTHON_INTERFACE_STRING_SIZE_H
#define MICROPYTHON_INTERFACE_STRING_SIZE_H

// `py/obj.h` needs `va_list`.
#include <stdarg.h>
#include "py/objstr.h"
#include "py/runtime.h"

static inline void micropython_check_join(size_t total, size_t length) {
    if (total > SIZE_MAX / 2 || length > SIZE_MAX / 2 - total) {
        m_malloc_fail(SIZE_MAX);
    }
}

// Only `str_join` has this macro in `objstr.c`. It has the variable `required_len`.
#undef GET_STR_LEN
#define GET_STR_LEN(object, length) \
    GET_STR_DATA_LEN(object, item_data, length); \
    (void)item_data; \
    micropython_check_join(required_len, length)

// `str_replace` has variables with these names. The other functions of `objstr.c` that call
// `vstr_init_len` replace nothing.
enum { num_replacements_done = 0, str_len = 0, old_len = 0, new_len = 0 };

// The result of `replace` has `length + count * (new - old)` bytes.
static inline void micropython_check_replace(size_t count, size_t length, size_t old, size_t new) {
    if (new > old && count > (SIZE_MAX / 2 - length) / (new - old)) {
        m_malloc_fail(SIZE_MAX);
    }
}

#define vstr_init_len(vstr, size) \
    (micropython_check_replace(num_replacements_done, str_len, old_len, new_len), vstr_init_len(vstr, size))

#if MICROPY_PY_BUILTINS_BYTEARRAY
#include "format_check.h"
#endif

#endif
