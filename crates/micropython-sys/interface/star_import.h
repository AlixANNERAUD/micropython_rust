// `arguments.h`, which the build script includes before `runtime.c`, includes this header.
//
// UPSTREAM(#17): with `MICROPY_CPYTHON_COMPAT`, `from name import *` reads the
// `__dict__` of a module and does not check its type. A script can give a module another
// `__dict__`. Remove this header when `mp_import_all` checks the type.
#ifndef MICROPYTHON_INTERFACE_STAR_IMPORT_H
#define MICROPYTHON_INTERFACE_STAR_IMPORT_H

// `py/obj.h` needs `va_list`.
#include <stdarg.h>
#include "py/runtime.h"

static inline mp_map_t *micropython_checked_dict_get_map(mp_obj_t object) {
    if (!mp_obj_is_dict_or_ordereddict(object)) {
        mp_raise_TypeError(MP_ERROR_TEXT("__dict__ must be a dictionary"));
    }
    return mp_obj_dict_get_map(object);
}

// The function above is before this line, so only the calls of `runtime.c` change.
#define mp_obj_dict_get_map micropython_checked_dict_get_map

#endif
