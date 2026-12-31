// UPSTREAM(compiler-counts): the compiler keeps the size of the value stack of a function, and the
// number of functions inside a function, in 16 bits. Both can wrap. The frame or the table of the
// functions is then too small. This header makes all 16-bit fields of `scope.h` and `emit.h` larger.
// The build script and `recursion.c` include it before each use of these structures, so that they
// have one layout. `micropython_checked_emit_bc_start_pass` checks the sizes that the virtual machine
// keeps in 16 bits. Remove this header when MicroPython checks these numbers.
#ifndef MICROPYTHON_INTERFACE_WIDE_COUNTS_H
#define MICROPYTHON_INTERFACE_WIDE_COUNTS_H

// The headers that `emit.h` includes come first: their types do not change.
#include "py/emitglue.h"
#include "py/lexer.h"
#include "py/parse.h"

// The code compares these fields with `int`. A 16-bit field gives no warning there.
#pragma GCC diagnostic ignored "-Wsign-compare"

#define uint16_t uint32_t
#include "py/emit.h"
#undef uint16_t

#endif
