// The build script includes this header before `sequence.c`.
//
// UPSTREAM(#90): `str`, `bytes`, `list` and `tuple` times a number multiply the length with
// no check, and then allocate the wrapped size. `mp_seq_multiply` writes all items. Remove this
// header when the callers check the product.
#ifndef MICROPYTHON_INTERFACE_REPEAT_SIZE_H
#define MICROPYTHON_INTERFACE_REPEAT_SIZE_H

// `py/obj.h` needs `va_list`.
#include <stdarg.h>
#include "py/runtime.h"

// The function of `sequence.c`, with its new name.
static void micropython_multiply(const void *items, size_t size, size_t length, size_t times, void *result);

// The caller wrote nothing in `result` before this call.
void mp_seq_multiply(const void *items, size_t size, size_t length, size_t times, void *result) {
    // The function of `sequence.c` turns `times` times also for no item, and `poll` cannot stop it.
    if (length == 0) {
        return;
    }
    if (times > SIZE_MAX / 2 / size / length) {
        m_malloc_fail(SIZE_MAX);
    }
    micropython_multiply(items, size, length, times, result);
}

// The function above is before this line, so this changes the definition of `sequence.c` only.
#define mp_seq_multiply micropython_multiply

#endif
