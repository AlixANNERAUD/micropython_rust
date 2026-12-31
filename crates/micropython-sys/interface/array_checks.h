// The build script includes this header before `objarray.c`, after `recursion.h`. It gives new
// names to some calls of that file, which has `bytearray`, `array` and `memoryview`.
#ifndef MICROPYTHON_INTERFACE_ARRAY_CHECKS_H
#define MICROPYTHON_INTERFACE_ARRAY_CHECKS_H

// `py/obj.h` needs `va_list`.
#include <stdarg.h>
#include <string.h>
#include "py/binary.h"
#include "py/gc.h"
#include "py/objtype.h"
#include "py/runtime.h"

// UPSTREAM(#78): a `memoryview` keeps the address of the items of an array. A function with a buffer
// keeps it too while a script runs. When the array grows, `m_renew` frees the old items. Here, the
// array grows in place, or it gets new items and the collector frees the old ones when nothing reaches
// them. Remove this function when an array with a view or a buffer in use cannot grow.
static inline void *micropython_array_grow(void *items, size_t old_size, size_t size) {
    // The block can be larger than the array knows: `m_realloc_maybe` would then shorten it. The number
    // of free items has 24 bits on a 32-bit target, and it can wrap.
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

// UPSTREAM(#80): the constructor allocates the length of the initialiser, then writes each item of its
// iterator. The iterator can give more items: that of a `range` near the largest integer wraps, and
// `__eq__` of a key can make the length of a dictionary or of a set too small (#15). Remove this function
// when `array_extend_impl` checks each index.
static inline mp_obj_t micropython_array_next(mp_obj_t iterator, size_t length, size_t index) {
    mp_obj_t item = mp_iternext(iterator);
    if (length != 0 && index == length && item != MP_OBJ_STOP_ITERATION) {
        mp_raise_ValueError(NULL);
    }
    return item;
}
// `len` and `i` are variables of `array_extend_impl`, the only function with this call.
#define mp_iternext(iterator) micropython_array_next(iterator, len, i)

#if MICROPY_PY_ARRAY
// UPSTREAM(#80): the constructor multiplies the length of the initialiser by the size of an item with
// no check for a wrap, then writes each item. The largest item has 8 bytes. Remove this function when
// `array_new` checks the multiplication.
static inline mp_obj_t micropython_array_length(mp_obj_t object) {
    mp_obj_t length = micropython_checked_obj_len_maybe(object);
    if (length != MP_OBJ_NULL && (size_t)MP_OBJ_SMALL_INT_VALUE(length) > (size_t)-1 / 8) {
        m_malloc_fail((size_t)-1);
    }
    return length;
}
#undef mp_obj_len_maybe
#define mp_obj_len_maybe micropython_array_length

// Without the feature for its numbers, MicroPython makes an array that keeps no value.
static inline size_t micropython_array_item_size(char order, char letter, size_t *align) {
    if ((!MICROPY_PY_BUILTINS_FLOAT && (letter == 'f' || letter == 'd'))
        || (MICROPY_LONGINT_IMPL == MICROPY_LONGINT_IMPL_NONE && (letter == 'q' || letter == 'Q'))) {
        mp_raise_ValueError(MP_ERROR_TEXT("bad typecode"));
    }
    return mp_binary_get_size(order, letter, align);
}
#define mp_binary_get_size micropython_array_item_size
#endif

#if MICROPY_PY_ARRAY && MICROPY_PY_BUILTINS_SLICE
// UPSTREAM(#81): `__int__` of a limit of a slice can make the array shorter after
// `objarray.c` read its length. Also, the start of a view and the number of free items of an array
// have `MP_OBJ_ARRAY_FREE_SIZE_BITS` bits, which are 24 on a 32-bit target. A longer array has no
// slices, so both numbers fit.
static inline bool micropython_array_slice(
    const size_t *length, mp_obj_t slice, mp_bound_slice_t *indexes) {
    if (*length > (size_t)-1 >> 8) {
        mp_raise_msg(&mp_type_OverflowError, MP_ERROR_TEXT("array too large"));
    }
    bool result = mp_seq_get_fast_slice_indexes(*length, slice, indexes);
    if (indexes->stop > (mp_int_t)*length) {
        indexes->stop = *length;
    }
    if (indexes->start > indexes->stop) {
        indexes->start = indexes->stop;
    }
    return result;
}
// The argument is the field `len` of the array, so the function reads it after `__int__`.
#define mp_seq_get_fast_slice_indexes(length, slice, indexes) \
    micropython_array_slice(&(length), slice, indexes)
#endif

#if MICROPY_PY_BUILTINS_MEMORYVIEW
// UPSTREAM(#82): `memoryview` reads the start of a view only from an object of its own
// type. From an instance of a subclass, it takes an address inside the items as their start. The
// collector does not see such an address and frees the items. See also
// `micropython_check_native_base` in `recursion.c`.
static inline mp_obj_t micropython_viewed_object(mp_obj_t object) {
    if (mp_obj_is_instance_type(mp_obj_get_type(object))) {
        // The parentheses keep the name from the macro of `recursion.h`.
        mp_obj_t native = (mp_obj_cast_to_native_base)(object, MP_OBJ_FROM_PTR(&mp_type_memoryview));
        if (native != MP_OBJ_NULL) {
            return native;
        }
    }
    return object;
}
// The type of `memoryview` takes the address of the function with no parentheses, so it gets the
// second function.
#define memoryview_make_new(...) \
    unchecked_memoryview_make_new(__VA_ARGS__); \
    static mp_obj_t (memoryview_make_new)(__VA_ARGS__) { \
        mp_obj_t object; \
        if (n_args == 1 && n_kw == 0) { \
            object = micropython_viewed_object(args[0]); \
            args = &object; \
        } \
        return unchecked_memoryview_make_new(type_in, n_args, n_kw, args); \
    } \
    static mp_obj_t unchecked_memoryview_make_new(__VA_ARGS__)
#endif

#endif
