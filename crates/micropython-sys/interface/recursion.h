// The build script includes this header before each file of MicroPython that has a recursion with
// no stack check: `sequence.c`, `objdict.c`, `objtuple.c`, `objtype.c` and `compile.c`. For
// `objmap.c`, see `micropython_checked_call_function_n_kw`. For `objarray.c`, see
// `micropython_checked_obj_len_maybe`.
//
// UPSTREAM(#3): MicroPython checks the stack when it calls a function of the
// script, but not when it compares nested lists, hashes nested tuples, calls an instance through
// another instance or compiles nested expressions. A short script then writes below the stack.
// Remove this header, `recursion.c` and `CHECKED_SOURCES` when MicroPython has these checks.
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
#define MICROPYTHON_CHECKED_comp (mp_cstack_check(), comp)

#endif
