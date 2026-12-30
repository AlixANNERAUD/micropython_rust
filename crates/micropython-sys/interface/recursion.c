// The functions that `recursion.h` puts in the place of functions of MicroPython.
#include "state.h"
#include "py/cstack.h"
#include "py/emit.h"
#include "py/objtype.h"
#include "py/runtime.h"

mp_obj_t micropython_checked_binary_op(mp_binary_op_t operation, mp_obj_t left, mp_obj_t right);
mp_obj_t micropython_checked_call_function_1(mp_obj_t function, mp_obj_t argument);
mp_obj_t micropython_checked_call_function_n_kw(
    mp_obj_t function, size_t positional, size_t keywords, const mp_obj_t *arguments);
mp_obj_t micropython_checked_call_method_n_kw(
    size_t positional, size_t keywords, const mp_obj_t *arguments);
mp_obj_t micropython_checked_call_method_self_n_kw(mp_obj_t method, mp_obj_t self,
    size_t positional, size_t keywords, const mp_obj_t *arguments);
bool micropython_checked_obj_equal(mp_obj_t left, mp_obj_t right);
mp_obj_t micropython_checked_obj_len_maybe(mp_obj_t object);
mp_obj_t micropython_checked_unary_op(mp_unary_op_t operation, mp_obj_t operand);
void micropython_checked_obj_cell_set(mp_obj_t cell, mp_obj_t object);
void micropython_checked_emit_bc_set_source_line(emit_t *emit, mp_uint_t line);

mp_obj_t micropython_checked_binary_op(mp_binary_op_t operation, mp_obj_t left, mp_obj_t right) {
    mp_cstack_check();
    return mp_binary_op(operation, left, right);
}

mp_obj_t micropython_checked_call_function_1(mp_obj_t function, mp_obj_t argument) {
    mp_cstack_check();
    return mp_call_function_1(function, argument);
}

mp_obj_t micropython_checked_call_function_n_kw(
    mp_obj_t function, size_t positional, size_t keywords, const mp_obj_t *arguments) {
    mp_cstack_check();
    mp_obj_t result = mp_call_function_n_kw(function, positional, keywords, arguments);
    // UPSTREAM(#7): `map` puts the arguments in a new array and keeps no pointer to it
    // during the call. A function can read them with an address inside the array, and the collector
    // then frees the array. Remove this line, and `objmap.c` from `CHECKED_SOURCES` in `build.rs`,
    // when `map` keeps the array.
    micropython_keep_alive(arguments);
    return result;
}

mp_obj_t micropython_checked_call_method_n_kw(
    size_t positional, size_t keywords, const mp_obj_t *arguments) {
    mp_cstack_check();
    return mp_call_method_n_kw(positional, keywords, arguments);
}

mp_obj_t micropython_checked_call_method_self_n_kw(mp_obj_t method, mp_obj_t self,
    size_t positional, size_t keywords, const mp_obj_t *arguments) {
    mp_cstack_check();
    // UPSTREAM(#5): `mp_obj_instance_call` has no `self` when `__call__` is
    // a class or a static method. MicroPython then gives a null pointer to it as the first
    // argument. Remove this condition when `mp_obj_instance_call` checks for it.
    if (self == MP_OBJ_NULL) {
        return mp_call_function_n_kw(method, positional, keywords, arguments);
    }
    return mp_call_method_self_n_kw(method, self, positional, keywords, arguments);
}

bool micropython_checked_obj_equal(mp_obj_t left, mp_obj_t right) {
    mp_cstack_check();
    return mp_obj_equal(left, right);
}

// UPSTREAM(#16): `bytearray` allocates the length that `__len__` gives. It then writes
// all items of the iterator, also after the end of that memory. With no length, it adds the items
// one by one. `dict.fromkeys` in `objdict.c` calls this function too: it then starts with an empty
// dictionary, which grows, and the result is the same. Remove this function, and `objarray.c` from
// `CHECKED_SOURCES` in `build.rs`, when `bytearray` compares the number of items with the length.
mp_obj_t micropython_checked_obj_len_maybe(mp_obj_t object) {
    if (mp_obj_is_instance_type(mp_obj_get_type(object))) {
        return MP_OBJ_NULL;
    }
    return mp_obj_len_maybe(object);
}

mp_obj_t micropython_checked_unary_op(mp_unary_op_t operation, mp_obj_t operand) {
    mp_cstack_check();
    return mp_unary_op(operation, operand);
}

// UPSTREAM(#20): `__build_class__` writes the new class in the value that the body of
// the class returns. This is the cell of `__class__`, but a script can return any object: the
// compiler accepts `return` in a class. As in CPython, this function ignores another object. The
// type of cells is private in `objcell.c`. It is the only type with an empty name and no `print`.
// Remove this function, and `modbuiltins.c` from `CHECKED_SOURCES` in `build.rs`, when
// `__build_class__` checks the type.
void micropython_checked_obj_cell_set(mp_obj_t cell, mp_obj_t object) {
    const mp_obj_type_t *type = mp_obj_get_type(cell);
    if (type->name == MP_QSTR_ && !MP_OBJ_TYPE_HAS_SLOT(type, print)) {
        mp_obj_cell_set(cell, object);
    }
}

void micropython_checked_emit_bc_set_source_line(emit_t *emit, mp_uint_t line) {
    mp_cstack_check();
    mp_emit_bc_set_source_line(emit, line);
}
