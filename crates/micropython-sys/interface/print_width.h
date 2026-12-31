// The build script includes this header before `mpprint.c`.
//
// UPSTREAM(#92): `format` does not check the width in its text, so a width of 2^31 or more can become
// negative. With `,` or `_`, `mp_print_strn` then reads after its table of padding. Remove this
// header when `str_to_int` of `objstr.c` checks the number.
#ifndef MICROPYTHON_INTERFACE_PRINT_WIDTH_H
#define MICROPYTHON_INTERFACE_PRINT_WIDTH_H

// `py/mpprint.h` needs `va_list`.
#include <stdarg.h>
#include "py/mpprint.h"

// The two functions of `mpprint.c` that read the separator have the variable `width`. They read the
// separator before they use the width to choose the padding.
enum { micropython_separator_position = PF_FLAG_SEP_POS };
#undef PF_FLAG_SEP_POS
#define PF_FLAG_SEP_POS (width = MAX(width, 0), micropython_separator_position)

#endif
