// The build script includes this header before `objdict.c`.
//
// UPSTREAM(#72): the constant dictionary of a built-in module or type is an ordered table.
// Without `OrderedDict`, MicroPython cannot add an item to such a table or remove one, and does not
// check this in a copy. It then reads or writes at the address 0. A copy thus becomes an ordinary
// dictionary. Remove this header when `mp_obj_dict_copy` does the same.
#ifndef MICROPYTHON_INTERFACE_DICTIONARY_COPY_H
#define MICROPYTHON_INTERFACE_DICTIONARY_COPY_H

#include <string.h>
#include "py/runtime.h"

// `copy` has the number of items of `source`, and an empty table of the same size.
static inline void micropython_copy_items(mp_map_t *copy, const mp_map_t *source) {
    if (source->is_ordered && !MICROPY_PY_COLLECTIONS_ORDEREDDICT) {
        copy->is_ordered = 0;
        copy->used = 0;
        for (size_t i = 0; i < source->used; i++) {
            mp_map_lookup(copy, source->table[i].key, MP_MAP_LOOKUP_ADD_IF_NOT_FOUND)->value = source->table[i].value;
        }
    } else {
        memcpy(copy->table, source->table, source->alloc * sizeof(mp_map_elem_t));
    }
}

// `objdict.c` calls `memcpy` only in `mp_obj_dict_copy`.
#define memcpy(table, source, size) micropython_copy_items(&other->map, &self->map)

#endif
