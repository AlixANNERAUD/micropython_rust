// The build script includes this header before `modstruct.c`. It gives new names to some calls of
// that file.
//
// UPSTREAM(#65): `modstruct.c` adds and multiplies the counts of a format with no check.
// The size of `'1073741823x' * 4 + '8x'` is 4 in 32 bits, and `pack` then writes 1 GB in 4 bytes.
// Each function reads the format with `mp_obj_str_get_str`, which checks it first here. Remove
// this check when `calc_size_items` has it.
//
// UPSTREAM(#66): `pack_into` and `unpack_from` get the address of the buffer, then call
// `__int__` or `__float__` of the script, which can move the buffer. They refuse an instance of a
// class here, so no code of the script runs. They also add the offset to the address before they
// check it. Remove these functions when `modstruct.c` gets the buffer after the last call.
#ifndef MICROPYTHON_INTERFACE_STRUCT_CHECKS_H
#define MICROPYTHON_INTERFACE_STRUCT_CHECKS_H

// `py/obj.h` needs `va_list`.
#include <stdarg.h>
#include <string.h>
#include "py/binary.h"
#include "py/objtype.h"
#include "py/runtime.h"
#include "py/smallint.h"

// A format whose bytes do not fit in the heap is of no use, so it is refused. This also limits the
// loops of `calc_size_items`, which `poll` cannot stop. A very large heap has a smaller limit: the size
// of the tuple of `unpack` must not wrap in 32 bits.
static inline const char *micropython_struct_format(mp_obj_t object) {
    const char *format = mp_obj_str_get_str(object);
    // As `get_fmt_type`.
    const char *next = format;
    char order = *next != '\0' && strchr("!@=<>", *next) != NULL ? *next++ : '@';
    order = order == '!' ? '>' : order;
    size_t heap = MP_STATE_MEM(area).gc_pool_end - MP_STATE_MEM(area).gc_pool_start;
    heap = MIN(heap, (size_t)MP_SMALL_INT_MAX / 2);
    size_t size = 0;
    for (; *next != '\0'; next++) {
        size_t count = 1;
        if (unichar_isdigit(*next)) {
            for (count = 0; unichar_isdigit(*next); next++) {
                size_t digit = *next - '0';
                if (count > (heap - digit) / 10) {
                    goto too_large;
                }
                count = count * 10 + digit;
            }
        }
        size_t width = 1;
        size_t align = 1;
        if (*next != 'x' && *next != 's') {
            // Without the `float` feature, MicroPython packs these letters as integers.
            if (!MICROPY_PY_BUILTINS_FLOAT && *next != '\0' && strchr("efd", *next) != NULL) {
                mp_raise_ValueError(MP_ERROR_TEXT("bad typecode"));
            }
            width = mp_binary_get_size(order, *next, &align);
        }
        size = (size + align - 1) & ~(align - 1);
        if (size > heap || count > (heap - size) / width) {
            goto too_large;
        }
        size += count * width;
    }
    return format;
too_large:
    mp_raise_ValueError(MP_ERROR_TEXT("struct too large"));
}

static inline void micropython_struct_number(mp_obj_t object) {
    if (mp_obj_is_instance_type(mp_obj_get_type(object))) {
        mp_raise_TypeError(MP_ERROR_TEXT("can't convert to int"));
    }
}

static inline mp_int_t micropython_struct_offset(mp_obj_t buffer, mp_obj_t object) {
    micropython_struct_number(object);
    mp_int_t offset = mp_obj_get_int(object);
    mp_buffer_info_t information;
    mp_get_buffer_raise(buffer, &information, MP_BUFFER_READ);
    // Without this check, the address can wrap. No test finds this: it needs a 32-bit target with
    // the buffer above the address 2^31.
    if (offset > (mp_int_t)information.len) {
        mp_raise_ValueError(MP_ERROR_TEXT("buffer too small"));
    }
    return offset;
}

static inline void micropython_struct_set(
    char order, char letter, mp_obj_t value, byte *start, byte **next) {
    micropython_struct_number(value);
    mp_binary_set_val(order, letter, value, start, next);
}

// The functions above are before these lines, so only the calls of `modstruct.c` change.
#define mp_obj_str_get_str micropython_struct_format
#define mp_obj_get_int(object) micropython_struct_offset(args[1], object)
#define mp_binary_set_val micropython_struct_set
// The value of `s` can be the buffer that `pack_into` writes.
#define memcpy memmove

#endif
