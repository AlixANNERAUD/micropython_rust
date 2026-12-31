// The build script includes this header before `map.c`.
//
// UPSTREAM(#63): `mp_set_rehash` changes the size of a set before it gets the larger table. If
// the heap is full, the size stays too large, and the next operation reads and writes after the end of
// the table. Remove this header when `mp_set_rehash` changes the size after the allocation.
#ifndef MICROPYTHON_INTERFACE_SET_GROWTH_H
#define MICROPYTHON_INTERFACE_SET_GROWTH_H

// `py/obj.h` needs `va_list`.
#include <stdarg.h>
#include "py/runtime.h"

// `mp_set_rehash` has a variable with this name. In `mp_set_init`, the set has no old table.
enum { old_alloc = 0 };

// Get a table for `size` objects. If the heap is full, give the set its old size again.
static inline mp_obj_t *micropython_new_set_table(mp_set_t *set, size_t old_size, size_t size) {
    mp_obj_t *table = m_malloc_maybe(sizeof(mp_obj_t) * size);
    if (table == NULL && size != 0) {
        set->alloc = old_size;
        // `mp_set_rehash` also lost this number.
        for (size_t i = 0; i < old_size; i++) {
            set->used += mp_set_slot_is_filled(set, i);
        }
        m_malloc_fail(sizeof(mp_obj_t) * size);
    }
    return table;
}

// `map.c` makes tables of two types. The second is the table of a set.
#undef m_new0
#define m_new0(type, count) MICROPYTHON_NEW_##type(count)
#define MICROPYTHON_NEW_mp_map_elem_t(count) ((mp_map_elem_t *)m_malloc0(sizeof(mp_map_elem_t) * (count)))
#define MICROPYTHON_NEW_mp_obj_t(count) micropython_new_set_table(set, old_alloc, count)

#endif
