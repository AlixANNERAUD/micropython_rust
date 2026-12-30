// The build script includes this header before `vstr.c`.
//
// `vstr.c` raises `RuntimeError` without a text when a buffer with a fixed size is full. Only the path
// of an import can fill such a buffer.
#ifndef MICROPYTHON_INTERFACE_PATH_ERROR_H
#define MICROPYTHON_INTERFACE_PATH_ERROR_H

// `py/obj.h` needs `va_list`.
#include <stdarg.h>
#include "py/runtime.h"

#define mp_raise_msg(type, text) mp_raise_msg(type, MP_ERROR_TEXT("path too long"))

#endif
