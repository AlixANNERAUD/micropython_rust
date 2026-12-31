// The build script includes this header before `vstr.c`.
//
// UPSTREAM(far-seek): `vstr_ensure_extra` cuts the size of the new buffer to 32 bits, and its sum
// can wrap on a 32-bit target. `gc_realloc` cannot round up the largest sizes: it then frees the
// block. `write` after a far `seek` of a `StringIO` or a `BytesIO` asks for such sizes, and then
// writes outside the buffer. Remove this part when `vstr.c` checks the size.
//
// `vstr.c` also raises `RuntimeError` without a text when a buffer with a fixed size is full. Only
// the path of an import can fill such a buffer.
#ifndef MICROPYTHON_INTERFACE_VSTR_CHECKS_H
#define MICROPYTHON_INTERFACE_VSTR_CHECKS_H

// `py/obj.h` needs `va_list`.
#include <stdarg.h>
#include "py/runtime.h"

// Get a buffer of `new_size` bytes that must hold `size` bytes. A size of at most `SIZE_MAX / 2`
// does not wrap in the sums of `vstr.c` and of the collector.
static inline void *micropython_grow_buffer(void *buffer, size_t size, size_t new_size) {
    if (size > SIZE_MAX / 2 || new_size < size) {
        m_malloc_fail(size);
    }
    return m_realloc(buffer, new_size);
}

// The two functions of `vstr.c` with this call have the variables `vstr` and `size`.
#undef m_renew
#define m_renew(type, buffer, old_size, new_size) micropython_grow_buffer(buffer, vstr->len + size, new_size)

#if MICROPY_ENABLE_EXTERNAL_IMPORT
#define mp_raise_msg(type, text) mp_raise_msg(type, MP_ERROR_TEXT("path too long"))
#endif

#endif
