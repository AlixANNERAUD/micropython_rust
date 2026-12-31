// The build script includes this header before `runtime.c`.
//
// UPSTREAM(#91): `arguments.c` has the function that makes a call with `*` or `**`. The
// function of `runtime.c` gets another name, and the linker removes it. Remove this header with
// `arguments.c`.
#ifndef MICROPYTHON_INTERFACE_ARGUMENTS_H
#define MICROPYTHON_INTERFACE_ARGUMENTS_H

#include "py/mpconfig.h"

#define mp_call_method_n_kw_var micropython_unused_call_method_n_kw_var

#if MICROPY_CPYTHON_COMPAT
#include "star_import.h"
#endif

#endif
