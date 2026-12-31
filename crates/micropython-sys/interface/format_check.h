// `string_size.h`, which the build script includes before `objstr.c`, includes this header.
//
// UPSTREAM(#86): `format` of a `bytearray` keeps an address inside the items while `__str__` of
// an argument runs. If the array grows there, the collector does not see such an address and frees the
// items. CPython has no `format` for a `bytearray`, so this raises `TypeError`. Remove this header when
// `bytearray` has no such method.
#ifndef MICROPYTHON_INTERFACE_FORMAT_CHECK_H
#define MICROPYTHON_INTERFACE_FORMAT_CHECK_H

// `py/obj.h` needs `va_list`.
#include <stdarg.h>
#include "py/objstr.h"
#include "py/runtime.h"

// `objstr.c` defines the function, then gives its address without parentheses to the method.
#define mp_obj_str_format(...) \
    unchecked_str_format(__VA_ARGS__); \
    mp_obj_t (mp_obj_str_format)(__VA_ARGS__) { \
        if (mp_obj_is_type(args[0], &mp_type_bytearray)) { \
            mp_raise_TypeError(NULL); \
        } \
        return unchecked_str_format(n_args, args, kwargs); \
    } \
    mp_obj_t unchecked_str_format(__VA_ARGS__)

#endif
