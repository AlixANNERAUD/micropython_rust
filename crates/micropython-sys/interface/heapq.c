// `heapq`: `extmod/modheapq.c` of MicroPython, with a correction of each comparison. The build script does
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
    // `modheapq.c` compares the result with `True` or with `False` only. `__bool__` can change the list too.
    mp_obj_t result = mp_obj_new_bool(mp_obj_is_true(mp_binary_op(operation, left, right)));
    if (heap->len != length) {
        mp_raise_msg(&mp_type_RuntimeError, MP_ERROR_TEXT("list changed during comparison"));
    }
    return result;
}

// Each function of `modheapq.c` that compares has these variables. It holds `item` and has another item
// twice in the list, once at `pos`. With `item` at `pos`, an exception leaves the list complete.
#define mp_binary_op(operation, left, right) \
    (heap->items[pos] = item, compare(heap, operation, left, right))
#include "extmod/modheapq.c"

#endif
