// The build script includes this header before `objnamedtuple.c`. `namedtuple('Point', 'x y')` is
// the usual form, and MicroPython splits the text only with `MICROPY_CPYTHON_COMPAT`, which the
// `extended-methods` feature sets for all files. This file has no other use of it.
#ifndef MICROPYTHON_INTERFACE_FIELD_NAMES_H
#define MICROPYTHON_INTERFACE_FIELD_NAMES_H

#include "py/mpconfig.h"

#undef MICROPY_CPYTHON_COMPAT
#define MICROPY_CPYTHON_COMPAT (1)

#endif
