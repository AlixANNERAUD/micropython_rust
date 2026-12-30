// The build script includes this header before `objstringio.c`.
//
// UPSTREAM(#18): with `MICROPY_CPYTHON_COMPAT`, `close` frees the buffer of a
// `StringIO` or a `BytesIO`, and `seek` from the end then reads it with no check. Without the
// option, `close` empties the buffer. Remove this header when `seek` checks for a closed object.
#include "py/mpconfig.h"

#undef MICROPY_CPYTHON_COMPAT
#define MICROPY_CPYTHON_COMPAT (0)
