// The build script includes this header before `objarray.c`, after `recursion.h`. It gives new
// names to some calls of that file, which has `bytearray`.
#ifndef MICROPYTHON_INTERFACE_ARRAY_CHECKS_H
#define MICROPYTHON_INTERFACE_ARRAY_CHECKS_H

// `py/obj.h` needs `va_list`.
#include <stdarg.h>
#include <string.h>
#include "py/binary.h"
#include "py/gc.h"
#include "py/objtype.h"
#include "py/runtime.h"

// UPSTREAM(#78): a function with a buffer keeps the address of the items while a script runs. When
// the array grows, `m_renew` frees the old items. Here, the array grows in place, or it gets new
// items and the collector frees the old ones when nothing reaches them. Remove this function when an
// array with a buffer in use cannot grow.
static inline void *micropython_array_grow(void *items, size_t old_size, size_t size) {
    // The block can be larger than the array knows: `m_realloc_maybe` would then shorten it.
    if (size <= gc_nbytes(items)) {
        return items;
    }
    void *result = m_realloc_maybe(items, size, false);
    if (result == NULL) {
        // The old items stay until a collection, so spare memory makes moves rare.
        result = m_malloc_maybe(size + size / 4);
        if (result == NULL) {
            result = m_new(byte, size);
        }
        memcpy(result, items, old_size);
    }
    return result;
}
// Each call in `objarray.c` has the type `byte`, so the counts are sizes in bytes.
#undef m_renew
#define m_renew(type, items, old_count, count) \
    ((type *)micropython_array_grow(items, old_count, count))

// UPSTREAM(#79): `mp_binary_set_val_array` calls `__int__` or `__float__` of the script
// after the caller chose the place of the item. The script can grow the array there. An instance
// of a class raises `TypeError` here, so no code of the script runs.
static inline void micropython_array_set(
    char type_code, void *items, size_t index, mp_obj_t value) {
    if (mp_obj_is_instance_type(mp_obj_get_type(value))) {
        mp_raise_TypeError(MP_ERROR_TEXT("can't convert to int"));
    }
    mp_binary_set_val_array(type_code, items, index, value);
}
#define mp_binary_set_val_array micropython_array_set

#endif
