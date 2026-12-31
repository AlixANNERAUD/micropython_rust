// The build script includes this header before `map.c`.
//
// UPSTREAM(ordered-dictionary-growth): `mp_map_lookup` adds 4 places to `alloc` of an ordered
// dictionary before it gets the larger table. If the heap is full, `alloc` stays too large, and the
// next items go after the end of the table. Only an ordered dictionary grows with `m_renew` in
// `map.c`. Remove this header when `mp_map_lookup` changes `alloc` after the allocation.
#ifndef MICROPYTHON_INTERFACE_ORDERED_DICTIONARY_H
#define MICROPYTHON_INTERFACE_ORDERED_DICTIONARY_H

// `py/obj.h` needs `va_list`. The inline functions of this header use `m_renew`, so it comes
// before the new name.
#include <stdarg.h>
#include "py/runtime.h"

static inline void *micropython_grow_table(
    size_t *places, size_t old_places, void *table, size_t bytes) {
    void *result = m_realloc_maybe(table, bytes, true);
    if (result == NULL) {
        *places = old_places;
        m_malloc_fail(bytes);
    }
    return result;
}

#undef m_renew
// `map` is the parameter of `mp_map_lookup`.
#define m_renew(type, table, old_places, new_places) \
    ((type *)micropython_grow_table(&map->alloc, old_places, table, sizeof(type) * (new_places)))

#endif
