// The functions that `recursion.h` puts in the place of functions of MicroPython.
#include "wide_counts.h"
#include "state.h"
#include "py/cstack.h"
#include "py/objtype.h"
#include "py/runtime.h"
#include "py/stream.h"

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
const mp_obj_type_t *micropython_checked_obj_get_type(mp_const_obj_t object);
mp_obj_t micropython_checked_tuple(mp_obj_t object);
void micropython_check_native_base(mp_obj_t object);
void micropython_check_super(mp_obj_t type, mp_obj_t object);
void micropython_checked_convert_member_lookup(
    mp_obj_t self, const mp_obj_type_t *type, mp_obj_t member, mp_obj_t *destination);
mp_obj_t micropython_native_stream(mp_obj_t object);
void micropython_checked_stream_write_adaptor(void *stream, const char *text, size_t length);
void micropython_checked_obj_cell_set(mp_obj_t cell, mp_obj_t object);
void micropython_checked_emit_bc_set_source_line(emit_t *emit, mp_uint_t line);
void micropython_checked_emit_bc_set_max_num_labels(emit_t *emit, mp_uint_t labels);
void micropython_checked_emit_bc_start_pass(emit_t *emit, pass_kind_t pass, scope_t *scope);
void micropython_checked_emit_bc_call_function(
    emit_t *emit, mp_uint_t positional, mp_uint_t keywords, mp_uint_t star_flags);
void micropython_checked_emit_bc_call_method(
    emit_t *emit, mp_uint_t positional, mp_uint_t keywords, mp_uint_t star_flags);
void micropython_checked_emit_bc_make_closure(emit_t *emit, scope_t *scope, mp_uint_t closed_over,
    mp_uint_t positional_defaults, mp_uint_t keyword_defaults);
void micropython_checked_emit_bc_unpack_ex(emit_t *emit, mp_uint_t left, mp_uint_t right);
void micropython_checked_emit_bc_unwind_jump(emit_t *emit, mp_uint_t label, mp_uint_t depth);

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
    // UPSTREAM(#80): on a 32-bit target, the length of a large `range` is not a small integer, and
    // `bytearray` reads its address as the length.
    mp_obj_t length = mp_obj_len_maybe(object);
    return length != MP_OBJ_NULL && !mp_obj_is_small_int(length) ? MP_OBJ_NULL : length;
}

mp_obj_t micropython_checked_unary_op(mp_unary_op_t operation, mp_obj_t operand) {
    mp_cstack_check();
    return mp_unary_op(operation, operand);
}

// UPSTREAM(#21): an instance of a subclass of a built-in type contains an
// object of that type. Before `super().__init__()`, a function is in its place. MicroPython reads
// the slots of its type to make an iterator and to get a buffer, and it reads it as a tuple. Both
// places get the type or the object here first. Remove the functions down to
// `micropython_check_native_base` when `objtype.c` checks for the function in these places.
static void check_initialised(mp_const_obj_t object) {
    if (object == MP_OBJ_FROM_PTR(&mp_native_base_init_wrapper_obj)) {
        mp_raise_msg(&mp_type_AttributeError, MP_ERROR_TEXT("call super().__init__() first"));
    }
}

const mp_obj_type_t *micropython_checked_obj_get_type(mp_const_obj_t object) {
    check_initialised(object);
    return mp_obj_get_type(object);
}

mp_obj_t micropython_checked_tuple(mp_obj_t object) {
    check_initialised(mp_obj_cast_to_native_base(object, MP_OBJ_FROM_PTR(&mp_type_tuple)));
    return object;
}

// A script can call the function with any argument: `__eq__` of another object receives it, and an
// instance of a subclass of `type` calls it. It writes in the instance, after its attributes, and
// this place exists only if a base class is a built-in type.
void micropython_check_native_base(mp_obj_t object) {
    const mp_obj_type_t *first = mp_obj_get_type(object);
    const mp_obj_type_t *type = first;
    while (type != NULL && mp_obj_is_instance_type(type)) {
        type = MP_OBJ_TYPE_GET_SLOT_OR_NULL(type, parent);
    }
    if (type == NULL || type == first || type == &mp_type_object) {
        mp_raise_TypeError(NULL);
    }
    #if MICROPY_PY_BUILTINS_MEMORYVIEW
    // UPSTREAM(#82): a second `__init__` replaces the view in the instance. Only the first view keeps
    // the start of the items, and a function in C can still use an address inside them.
    mp_obj_instance_t *instance = MP_OBJ_TO_PTR(object);
    if (mp_obj_is_exact_type(instance->subobj[0], &mp_type_memoryview)) {
        mp_raise_TypeError(NULL);
    }
    #endif
}

// UPSTREAM(#22): `super().name()` makes no object, so nothing checks its two
// values: `__class__` and the first parameter of the function. `super(type, object)` accepts a tuple
// of types. MicroPython then reads any object as a type or as an instance. Remove this function when
// both forms make this check.
void micropython_check_super(mp_obj_t type, mp_obj_t object) {
    mp_obj_t class = MP_OBJ_FROM_PTR(mp_obj_get_type(object));
    if (class == MP_OBJ_FROM_PTR(&mp_type_type)) {
        class = object;
    }
    // `mp_obj_is_subclass_fast` compares `type` with the class and its base classes, so it refuses a
    // value that is not a type. It does not know that each class is a subclass of `object`.
    if (type != MP_OBJ_FROM_PTR(&mp_type_object) && !mp_obj_is_subclass_fast(class, type)) {
        mp_raise_TypeError(NULL);
    }
}

// UPSTREAM(#24): `list.append` is a method with no `self`. MicroPython checks
// that its first argument is a list. If a script reads the method from a subclass of `list`, there
// is no check. This method object replaces the one of MicroPython. It accepts an object of the
// built-in type, or an instance of a subclass, which contains such an object. Remove it, with its
// type and `micropython_checked_convert_member_lookup`, when MicroPython has this check.
typedef struct {
    mp_obj_base_t base;
    const mp_obj_type_t *type;
    mp_obj_t function;
} method_t;

static mp_obj_t method_call(
    mp_obj_t self, size_t positional, size_t keywords, const mp_obj_t *arguments) {
    const method_t *method = MP_OBJ_TO_PTR(self);
    if (positional == 0) {
        mp_raise_TypeError(NULL);
    }
    mp_obj_t object = arguments[0];
    if (mp_obj_is_instance_type(mp_obj_get_type(object))) {
        object = mp_obj_cast_to_native_base(object, MP_OBJ_FROM_PTR(method->type));
        check_initialised(object);
    }
    if (object == MP_OBJ_NULL || mp_obj_get_type(object) != method->type) {
        mp_raise_TypeError(MP_ERROR_TEXT("argument has wrong type"));
    }
    return mp_call_method_self_n_kw(
        method->function, object, positional - 1, keywords, arguments + 1);
}

static MP_DEFINE_CONST_OBJ_TYPE(
    method_type, MP_QSTR_function, MP_TYPE_FLAG_BINDS_SELF, call, method_call);

void micropython_checked_convert_member_lookup(
    mp_obj_t self, const mp_obj_type_t *type, mp_obj_t member, mp_obj_t *destination) {
    // `object` checks the arguments of its methods.
    if (self == MP_OBJ_NULL && mp_obj_is_native_type(type) && type != &mp_type_object
        && mp_obj_is_fun(member)) {
        method_t *method = mp_obj_malloc(method_t, &method_type);
        method->type = type;
        method->function = member;
        destination[0] = MP_OBJ_FROM_PTR(method);
        return;
    }
    mp_convert_member_lookup(self, type, member, destination);
}

// UPSTREAM(#23): a subclass of `io.StringIO` has the stream functions of its base
// class. They need the built-in object, but `json` gives the instance to them. Only a built-in type
// has such functions, so an instance that has them contains a built-in object. Remove both
// functions, and `modjson.c` from `CHECKED_SOURCES` in `build.rs`, when MicroPython gives the
// built-in object.
mp_obj_t micropython_native_stream(mp_obj_t object) {
    const mp_obj_type_t *type = mp_obj_get_type(object);
    if (mp_obj_is_instance_type(type) && MP_OBJ_TYPE_HAS_SLOT(type, protocol)) {
        object = ((mp_obj_instance_t *)MP_OBJ_TO_PTR(object))->subobj[0];
        check_initialised(object);
    }
    return object;
}

void micropython_checked_stream_write_adaptor(void *stream, const char *text, size_t length) {
    mp_obj_t native = micropython_native_stream(MP_OBJ_FROM_PTR(stream));
    mp_stream_write_adaptor(MP_OBJ_TO_PTR(native), text, length);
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

// UPSTREAM(#95): the functions below check the numbers that the bytecode or a frame
// keeps in fewer bits than the compiler counts. Remove each one when MicroPython checks its number.
static void check_count(size_t count, size_t maximum) {
    if (count > maximum) {
        mp_raise_msg(&mp_type_SyntaxError, MP_ERROR_TEXT("too complex to compile"));
    }
}

// `break` and `continue` keep the number of a target in 16 bits, and use the highest bit as a flag.
void micropython_checked_emit_bc_set_max_num_labels(emit_t *emit, mp_uint_t labels) {
    check_count(labels, MP_EMIT_BREAK_FROM_FOR);
    emit_bc_set_max_num_labels(emit, labels);
}

void micropython_checked_emit_bc_start_pass(emit_t *emit, pass_kind_t pass, scope_t *scope) {
    // The bytecode has one byte for the local of each cell. The locals have their numbers before the
    // second pass, which has an `assert` for this.
    if (pass == MP_PASS_STACK_SIZE) {
        for (size_t i = 0; i < scope->id_info_len; ++i) {
            if (scope->id_info[i].kind == ID_INFO_KIND_CELL) {
                check_count(scope->id_info[i].local_num, UINT8_MAX);
            }
        }
    }
    // `n_state` of a frame has 16 bits. The stack has its size after the second pass, and no code
    // runs before the last one.
    if (pass == MP_PASS_CODE_SIZE) {
        // Each number alone first, because the sum can wrap.
        check_count(scope->stack_size, UINT16_MAX);
        check_count(scope->num_locals + scope->stack_size, UINT16_MAX);
    }
    mp_emit_bc_start_pass(emit, pass, scope);
}

// The bytecode has one byte for each of these numbers. The virtual machine then moves the value stack
// by another number than the compiler counted.
void micropython_checked_emit_bc_call_function(
    emit_t *emit, mp_uint_t positional, mp_uint_t keywords, mp_uint_t star_flags) {
    check_count(positional | keywords, UINT8_MAX);
    mp_emit_bc_call_function(emit, positional, keywords, star_flags);
}

void micropython_checked_emit_bc_call_method(
    emit_t *emit, mp_uint_t positional, mp_uint_t keywords, mp_uint_t star_flags) {
    check_count(positional | keywords, UINT8_MAX);
    mp_emit_bc_call_method(emit, positional, keywords, star_flags);
}

void micropython_checked_emit_bc_make_closure(emit_t *emit, scope_t *scope, mp_uint_t closed_over,
    mp_uint_t positional_defaults, mp_uint_t keyword_defaults) {
    check_count(closed_over, UINT8_MAX);
    mp_emit_bc_make_closure(emit, scope, closed_over, positional_defaults, keyword_defaults);
}

void micropython_checked_emit_bc_unpack_ex(emit_t *emit, mp_uint_t left, mp_uint_t right) {
    check_count(left | right, UINT8_MAX);
    mp_emit_bc_unpack_ex(emit, left, right);
}

// The number of blocks that `break` or `continue` leaves has 7 bits.
void micropython_checked_emit_bc_unwind_jump(emit_t *emit, mp_uint_t label, mp_uint_t depth) {
    check_count(depth, 0x7f);
    mp_emit_bc_unwind_jump(emit, label, depth);
}
