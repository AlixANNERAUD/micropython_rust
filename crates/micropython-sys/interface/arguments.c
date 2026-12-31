// A call with `*` or `**`.
//
// UPSTREAM(#91): `mp_call_prepare_args_n_kw_var` of `runtime.c` reads the lengths of the
// objects, makes an array and copies the items with no check of its room. A `__len__` of a script
// can give any number. A list or a dictionary can grow after the read. The keywords that follow a
// mapping can have no room. This function follows the one of MicroPython (MIT, see `NOTICE`), and
// checks the room before each item. Remove this file and `arguments.h` when `runtime.c` does so.
#include <string.h>

#include "py/runtime.h"
#include "py/smallint.h"

typedef struct {
    mp_obj_t *items;
    size_t length;
    size_t room;
} arguments_t;

// Make room for `count` more items. Each sum is less than the size of the heap.
static void reserve(arguments_t *arguments, size_t count) {
    size_t needed = arguments->length + count;
    if (needed > arguments->room) {
        // At least twice the room, so that a long iterator costs few allocations.
        size_t room = MAX(needed, 2 * arguments->room);
        arguments->items = m_renew(mp_obj_t, arguments->items, arguments->room, room);
        arguments->room = room;
    }
}

static void append(arguments_t *arguments, mp_obj_t item) {
    reserve(arguments, 1);
    arguments->items[arguments->length++] = item;
}

static void append_keyword(arguments_t *arguments, mp_obj_t name, mp_obj_t value) {
    append(arguments, name);
    append(arguments, value);
}

static mp_obj_t keyword_name(mp_obj_t key) {
    return mp_obj_is_qstr(key) ? key : mp_obj_str_intern_checked(key);
}

mp_obj_t mp_call_method_n_kw_var(bool have_self, size_t n_args_n_kw, const mp_obj_t *args) {
    mp_obj_t function = *args++;
    mp_obj_t self = MP_OBJ_NULL;
    if (have_self) {
        self = *args++; // Can be `MP_OBJ_NULL`.
    }
    size_t positional = n_args_n_kw & 0xff;
    size_t keywords = (n_args_n_kw >> 8) & 0xff;
    // The bit `i` is set if the positional argument `i` has a `*`.
    mp_uint_t stars = MP_OBJ_SMALL_INT_VALUE(args[positional + 2 * keywords]);

    arguments_t arguments = {.room = 1 + positional + 2 * keywords};
    arguments.items = m_new(mp_obj_t, arguments.room);
    if (self != MP_OBJ_NULL) {
        append(&arguments, self);
    }

    for (size_t i = 0; i < positional; i++) {
        mp_obj_t argument = args[i];
        // The compiler refuses a `*` after this number of arguments.
        if (i >= MP_SMALL_INT_BITS || !((stars >> i) & 1)) {
            append(&arguments, argument);
        } else if (mp_obj_is_type(argument, &mp_type_tuple) || mp_obj_is_type(argument, &mp_type_list)) {
            // The length is exact, because no script runs before the end of the copy.
            size_t length;
            mp_obj_t *items;
            mp_obj_get_array(argument, &length, &items);
            // Also room for the arguments that follow, so that one `*` costs one allocation.
            reserve(&arguments, length + positional - i - 1 + 2 * keywords);
            memcpy(arguments.items + arguments.length, items, length * sizeof(mp_obj_t));
            arguments.length += length;
        } else {
            mp_obj_iter_buf_t buffer;
            mp_obj_t iterator = mp_getiter(argument, &buffer);
            mp_obj_t item;
            while ((item = mp_iternext(iterator)) != MP_OBJ_STOP_ITERATION) {
                append(&arguments, item);
            }
        }
    }

    size_t count = arguments.length;
    for (size_t i = 0; i < keywords; i++) {
        mp_obj_t key = args[positional + 2 * i];
        mp_obj_t value = args[positional + 2 * i + 1];
        if (key != MP_OBJ_NULL) {
            append_keyword(&arguments, key, value);
        } else if (mp_obj_is_type(value, &mp_type_dict)) {
            mp_map_t *map = mp_obj_dict_get_map(value);
            for (size_t slot = 0; slot < map->alloc; slot++) {
                if (mp_map_slot_is_filled(map, slot)) {
                    append_keyword(&arguments, keyword_name(map->table[slot].key), map->table[slot].value);
                }
            }
        } else {
            // A mapping: get each key from `keys`, then its value.
            mp_obj_t method[3];
            mp_load_method(value, MP_QSTR_keys, method);
            mp_obj_t iterator = mp_getiter(mp_call_method_n_kw(0, 0, method), NULL);
            mp_obj_t item;
            while ((item = mp_iternext(iterator)) != MP_OBJ_STOP_ITERATION) {
                mp_obj_t name = keyword_name(item);
                mp_load_method(value, MP_QSTR___getitem__, method);
                method[2] = name;
                append_keyword(&arguments, name, mp_call_method_n_kw(1, 0, method));
            }
        }
    }

    mp_obj_t result = mp_call_function_n_kw(function, count, (arguments.length - count) / 2, arguments.items);
    m_del(mp_obj_t, arguments.items, arguments.room);
    return result;
}
