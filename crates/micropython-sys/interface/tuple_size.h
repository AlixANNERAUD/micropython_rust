// The build script includes this header before `objtuple.c`.
//
// UPSTREAM(size-wrap): the size in bytes of a tuple can wrap. For a size of 0 bytes, `m_malloc`
// gives no block and no error, and `mp_obj_new_tuple` then writes at the address 0. Remove this
// header when the multiplication of a tuple checks the product.
#ifndef MICROPYTHON_INTERFACE_TUPLE_SIZE_H
#define MICROPYTHON_INTERFACE_TUPLE_SIZE_H

// `py/obj.h` needs `va_list`.
#include <stdarg.h>
#include "py/objtuple.h"

static inline void *micropython_new_tuple_block(size_t length, const mp_obj_type_t *type) {
    if (length > SIZE_MAX / 2 / sizeof(mp_obj_t)) {
        m_malloc_fail(SIZE_MAX);
    }
    return mp_obj_malloc_helper(offsetof(mp_obj_tuple_t, items) + sizeof(mp_obj_t) * length, type);
}

// Only `mp_obj_new_tuple` has this call in `objtuple.c`.
#undef mp_obj_malloc_var
#define mp_obj_malloc_var(struct_type, field, type, length, object_type) \
    ((struct_type *)micropython_new_tuple_block(length, object_type))

#endif
