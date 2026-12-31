// Corrections of MicroPython that change no file of MicroPython. The build script includes this
// header before each file of `CHECKED_SOURCES`. The header gives new names to some functions, and
// `recursion.c` contains the functions with these names. Each correction has a mark `UPSTREAM`.
//
// The first one is a stack check, for `sequence.c`, `objdict.c`, `objtuple.c`, `objtype.c` and
// `compile.c`. The other corrections have no relation to the stack. For
// `objmap.c`, see `micropython_checked_call_function_n_kw`. For `objarray.c`, see
// `micropython_checked_obj_len_maybe`. For `modbuiltins.c`, see `micropython_checked_obj_cell_set`.
// For `modjson.c`, see `micropython_native_stream`.
//
// UPSTREAM(#3): MicroPython checks the stack when it calls a function of the
// script, but not when it compares nested lists, hashes nested tuples, calls an instance through
// another instance or compiles nested expressions. A short script then writes below the stack.
// Remove the names down to `MICROPYTHON_CHECKED_comp` when MicroPython has these checks. Remove this
// header, `recursion.c` and `CHECKED_SOURCES` when no correction is left.
#ifndef MICROPYTHON_INTERFACE_RECURSION_H
#define MICROPYTHON_INTERFACE_RECURSION_H

// Each function below is in another file than the calls. The new name changes the calls and the
// prototype only. `recursion.c` checks the stack and then calls the real function.
#define mp_binary_op micropython_checked_binary_op
#define mp_call_function_1 micropython_checked_call_function_1
#define mp_call_function_n_kw micropython_checked_call_function_n_kw
#define mp_call_method_n_kw micropython_checked_call_method_n_kw
#define mp_call_method_self_n_kw micropython_checked_call_method_self_n_kw
#define mp_obj_equal micropython_checked_obj_equal
#define mp_obj_len_maybe micropython_checked_obj_len_maybe
#define mp_unary_op micropython_checked_unary_op
// `compile_node` calls it for each node that has children.
#define mp_emit_bc_set_source_line micropython_checked_emit_bc_set_source_line

// These functions of `compile.c` call themselves, with no call to another file that can have the
// check. The first argument is `comp` in each call and `compiler_t *comp` in the definition. With
// the prefix, `comp` becomes the check and `compiler_t` stays, so only the calls change.
#define c_assign(compiler, node, kind) c_assign(MICROPYTHON_CHECKED_##compiler, node, kind)
#define c_del_stmt(compiler, node) c_del_stmt(MICROPYTHON_CHECKED_##compiler, node)
#define c_if_cond(compiler, node, jump_if, label) \
    c_if_cond(MICROPYTHON_CHECKED_##compiler, node, jump_if, label)
#define compile_with_stmt_helper(compiler, count, nodes, body) \
    compile_with_stmt_helper(MICROPYTHON_CHECKED_##compiler, count, nodes, body)
#define compile_async_with_stmt_helper(compiler, count, nodes, body) \
    compile_async_with_stmt_helper(MICROPYTHON_CHECKED_##compiler, count, nodes, body)
#define MICROPYTHON_CHECKED_compiler_t compiler_t
#if defined(__wasm__)
// These functions use only 16 bytes for each level in linear memory, but up to 350 bytes of the stack
// of the engine. See `MICROPYTHON_STACK_MAXIMUM`. The check counts the used stack twice.
#define MICROPYTHON_CHECKED_comp (micropython_check_stack(mp_cstack_usage()), comp)
#else
#define MICROPYTHON_CHECKED_comp (mp_cstack_check(), comp)
#endif

// UPSTREAM(#21): see `micropython_checked_obj_get_type`.
// `objtuple.c` calls this function with `obj`. The definition in `objtype.c` starts with `mp_obj_t`.
#define mp_obj_cast_to_native_base(object, type) \
    mp_obj_cast_to_native_base(MICROPYTHON_CHECKED_##object, type)
#define MICROPYTHON_CHECKED_mp_obj_t mp_obj_t
#define MICROPYTHON_CHECKED_obj micropython_checked_tuple(obj)
// `objtype.c` defines this function and then gives its address, without parentheses, to the object
// that scripts call. That object gets the second function, which checks the first argument.
#define native_base_init_wrapper(...) \
    unchecked_native_base_init_wrapper(__VA_ARGS__); \
    static mp_obj_t (native_base_init_wrapper)(__VA_ARGS__) { \
        micropython_check_native_base(args[0]); \
        return unchecked_native_base_init_wrapper(n_args, args, kw_args); \
    } \
    static mp_obj_t unchecked_native_base_init_wrapper(__VA_ARGS__)

// UPSTREAM(#22): see `micropython_check_super`. The macro changes the definition
// in the same way as for `native_base_init_wrapper`. `super(...).name` and `super().name()` both
// call this function.
#define super_attr(...) \
    unchecked_super_attr(__VA_ARGS__); \
    static void (super_attr)(__VA_ARGS__) { \
        mp_obj_super_t *self = MP_OBJ_TO_PTR(self_in); \
        micropython_check_super(self->type, self->obj); \
        unchecked_super_attr(self_in, attr, dest); \
    } \
    static void unchecked_super_attr(__VA_ARGS__)

// UPSTREAM(#22): `super` in a class method keeps the class, and not an instance.
// To look in a built-in base type, `mp_obj_class_lookup` then reads `subobj[0]` of an instance in
// the memory of the class. It does this in two places. The first argument of each call here is
// their code, and the prefix puts a check of the type before it. A built-in method then has no
// `self`, and checks its first argument. The second place looks in `None`, which has no attribute.
// When `super_attr` or `mp_obj_class_lookup` checks for a class, remove `mp_load_method_maybe` with
// its two prefixes, and define `MICROPYTHON_CHECKED_obj_obj` as `obj_obj`. The correction of
// #24 also uses `mp_convert_member_lookup`.
#define mp_convert_member_lookup(self, type, member, destination) \
    micropython_checked_convert_member_lookup( \
        MICROPYTHON_CHECKED_##self, MICROPYTHON_CHECKED_##type, member, destination)
#define mp_load_method_maybe(object, attribute, destination) \
    mp_load_method_maybe(MICROPYTHON_CHECKED_##object, attribute, destination)
#define MICROPYTHON_CHECKED_MP_OBJ_NULL MP_OBJ_NULL
#define MICROPYTHON_CHECKED_self_in self_in
#define MICROPYTHON_CHECKED_obj_obj \
    obj_obj != MP_OBJ_FROM_PTR(obj) && mp_obj_is_native_type(obj->base.type) ? MP_OBJ_NULL : obj_obj
#define MICROPYTHON_CHECKED_lookup \
    mp_obj_is_native_type(lookup->obj->base.type) ? mp_const_none : lookup

// UPSTREAM(#24): see `micropython_checked_convert_member_lookup`. For a
// method that a class has from a built-in type, this gives the built-in type and not the class. The
// two other names keep the second call and the declaration in `runtime.h` as they are.
#define MICROPYTHON_CHECKED_org_type mp_obj_is_native_type(type) ? type : org_type
#define MICROPYTHON_CHECKED_type type
#define MICROPYTHON_CHECKED_const const

// UPSTREAM(#20): see `micropython_checked_obj_cell_set`. This function is
// `static inline` in `obj.h`, so the new name must come after it.
#include "py/obj.h"
mp_obj_t micropython_checked_tuple(mp_obj_t object);
void micropython_check_native_base(mp_obj_t object);
void micropython_check_super(mp_obj_t type, mp_obj_t object);
void micropython_checked_obj_cell_set(mp_obj_t cell, mp_obj_t object);
#define mp_obj_cell_set micropython_checked_obj_cell_set

// UPSTREAM(#21): only the calls with this argument read the type of the object
// of the built-in type. The compiler knows the result of the comparison.
const mp_obj_type_t *micropython_checked_obj_get_type(mp_const_obj_t object);
#define mp_obj_get_type(object) \
    (__builtin_strcmp(#object, "self->subobj[0]") == 0 ? micropython_checked_obj_get_type(object) \
                                                       : mp_obj_get_type(object))

// UPSTREAM(#25): `__dict__` of a built-in type is the table of its methods. A
// method from this table does not check its first argument. The macro changes the definition as for
// `super_attr`: a built-in type has no `__dict__`. Remove it when these methods have the check.
#if MICROPY_CPYTHON_COMPAT
#define type_attr(...) \
    unchecked_type_attr(__VA_ARGS__); \
    static void (type_attr)(__VA_ARGS__) { \
        const mp_obj_type_t *self = MP_OBJ_TO_PTR(self_in); \
        if (attr != MP_QSTR___dict__ || mp_obj_is_instance_type(self)) { \
            unchecked_type_attr(self_in, attr, dest); \
        } \
    } \
    static void unchecked_type_attr(__VA_ARGS__)
#endif

// UPSTREAM(#23): see `micropython_native_stream`. `json.dump` writes with the first
// function. `json.load` uses its parameter again after the call, so the macro changes it.
#include "py/stream.h"
mp_obj_t micropython_native_stream(mp_obj_t object);
void micropython_checked_stream_write_adaptor(void *stream, const char *text, size_t length);
#define mp_stream_write_adaptor micropython_checked_stream_write_adaptor
#define mp_get_stream_raise(object, flags) MICROPYTHON_CHECKED_##flags(object, flags)
#define MICROPYTHON_CHECKED_MP_STREAM_OP_WRITE (mp_get_stream_raise)
#define MICROPYTHON_CHECKED_MP_STREAM_OP_READ(object, flags) \
    (mp_get_stream_raise)(object = micropython_native_stream(object), flags)

// UPSTREAM(#95): the compiler writes numbers in fields that are too small, and its
// `assert`s are off. Each function below checks a number before `compile.c` gives it to the emitter.
#define emit_bc_set_max_num_labels micropython_checked_emit_bc_set_max_num_labels
#define mp_emit_bc_call_function micropython_checked_emit_bc_call_function
#define mp_emit_bc_call_method micropython_checked_emit_bc_call_method
#define mp_emit_bc_make_closure micropython_checked_emit_bc_make_closure
#define mp_emit_bc_start_pass micropython_checked_emit_bc_start_pass
#define mp_emit_bc_unpack_ex micropython_checked_emit_bc_unpack_ex
#define mp_emit_bc_unwind_jump micropython_checked_emit_bc_unwind_jump

// UPSTREAM(#97): in the `else` block of `async for`, the iterable is still on the value
// stack. A `break` or a `continue` there jumps to the loop around it and does not remove the iterable.
// Without the labels of this loop, the compiler gives the error of a jump outside a loop. The first
// argument is `comp` in the call and `compiler_t *comp` in the definition, so the prefix gives the call
// and the definition different names.
#define compile_async_for_stmt(compiler, node) MICROPYTHON_ASYNC_FOR_##compiler, node)
#define MICROPYTHON_ASYNC_FOR_comp compile_async_for_stmt_alone(comp
#define MICROPYTHON_ASYNC_FOR_compiler_t \
    unchecked_async_for_stmt(compiler_t *comp, mp_parse_node_struct_t *pns); \
    static void compile_async_for_stmt_alone(compiler_t *comp, mp_parse_node_struct_t *pns) { \
        uint16_t break_label = comp->break_label; \
        uint16_t continue_label = comp->continue_label; \
        comp->break_label = comp->continue_label = INVALID_LABEL; \
        unchecked_async_for_stmt(comp, pns); \
        comp->break_label = break_label; \
        comp->continue_label = continue_label; \
    } \
    static void unchecked_async_for_stmt(compiler_t

#endif
