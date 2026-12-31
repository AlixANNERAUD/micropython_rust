// `heapq`: `extmod/modheapq.c` of MicroPython, with a check after each comparison. The build script does
// not compile `extmod/modheapq.c` by itself.
#include "py/objlist.h"
#include "py/runtime.h"

#if MICROPY_PY_HEAPQ

// UPSTREAM(#15): `__lt__` of an item can make the list shorter. MicroPython then writes after
// the end of its items. As in CPython, a change of the length raises `RuntimeError`. Remove this
// function when the loops of `modheapq.c` read the length again after each comparison.
static mp_obj_t compare(
    const mp_obj_list_t *heap, mp_binary_op_t operation, mp_obj_t left, mp_obj_t right) {
    size_t length = heap->len;
    mp_obj_t result = mp_binary_op(operation, left, right);
    if (heap->len != length) {
        mp_raise_msg(&mp_type_RuntimeError, MP_ERROR_TEXT("list changed during comparison"));
    }
    return result;
}

// Each function of `modheapq.c` that compares has the variable `heap`.
#define mp_binary_op(operation, left, right) compare(heap, operation, left, right)
#include "extmod/modheapq.c"

#endif
