// Modules of bytecode that the program gives. Only `micropython_find_module` calls the loader of
// MicroPython (`py/persistentcode.c`), so a script cannot load bytecode.
#include "state.h"

#if MICROPYTHON_FEATURE_BYTECODE

#include "py/builtin.h"
#include "py/cstack.h"
#include "py/emit.h"
#include "py/objtuple.h"
#include "py/persistentcode.h"
#include "py/runtime.h"

// A table of names has 16 bits for the number of a name. Without this check, a name after the last number
// would become another name. The tests with `collect-always` have a small limit, because the time to add a
// name increases with the number of names.
#if MICROPYTHON_FEATURE_COLLECT_ALWAYS
#define LARGEST_NAME (5000)
#else
#define LARGEST_NAME (UINT16_MAX)
#endif

void micropython_check_name(qstr name) {
    if (name > LARGEST_NAME) {
        mp_raise_msg(&mp_type_RuntimeError, MP_ERROR_TEXT("too many names"));
    }
}

// `emitbc.c` calls this function for each name in the code of a script.
qstr_short_t micropython_checked_use_qstr(mp_emit_common_t *emit, qstr name);
qstr_short_t micropython_checked_use_qstr(mp_emit_common_t *emit, qstr name) {
    micropython_check_name(name);
    return mp_emit_common_use_qstr(emit, name);
}

// `persistentcode.c` calls this function for each name of a module. The header declares the real function
// only with the option of the loader.
qstr qstr_from_strn_static(const char *text, size_t length);
qstr micropython_checked_from_strn_static(const char *text, size_t length);
qstr micropython_checked_from_strn_static(const char *text, size_t length) {
    qstr name = qstr_from_strn_static(text, length);
    micropython_check_name(name);
    return name;
}

// The build script gives the names of the next two functions to the calls in `persistentcode.c`. The
// loader calls itself for each function in a function and for each tuple in a tuple, and has no check
// of the stack.
const uint8_t *micropython_checked_try_read_rom(mp_reader_t *reader, size_t length);
const uint8_t *micropython_checked_try_read_rom(mp_reader_t *reader, size_t length) {
    mp_cstack_check();
    return mp_reader_try_read_rom(reader, length);
}

mp_obj_t micropython_checked_new_tuple(size_t count, const mp_obj_t *items);
mp_obj_t micropython_checked_new_tuple(size_t count, const mp_obj_t *items) {
    mp_cstack_check();
    return mp_obj_new_tuple(count, items);
}

#if !MICROPY_PY_BUILTINS_SLICE

// UPSTREAM(#58): the virtual machine takes an opcode that it does not have as a small integer, and its
// stack is then wrong. `mpy-cross` makes one such opcode, for a slice. The build script thus adds it to
// `vm.c`, and it calls this function. Only the types of `bytearray` and `memoryview`, which are not
// there, use the type.
MP_DEFINE_CONST_OBJ_TYPE(mp_type_slice, MP_QSTR_slice, MP_TYPE_FLAG_NONE);

mp_obj_t mp_obj_new_slice(mp_obj_t start, mp_obj_t stop, mp_obj_t step) {
    (void)start;
    (void)stop;
    (void)step;
    mp_raise_NotImplementedError(MP_ERROR_TEXT("slice"));
}

#endif

typedef struct {
    nlr_jump_callback_node_t callback;
    qstr name;
    mp_obj_dict_t *locals;
} import_t;

// An exception or a stop left the body of the module. The virtual machine restores the globals.
static void cancel_import(void *context) {
    import_t *import = context;
    mp_locals_set(import->locals);
    mp_map_lookup(&MP_STATE_VM(mp_loaded_modules_dict).map, MP_OBJ_NEW_QSTR(import->name), MP_MAP_LOOKUP_REMOVE_IF_FOUND);
}

void micropython_run_bytecode(mp_module_context_t *module, qstr name, const uint8_t *data, size_t length) {
    // The data stays valid, so the code, the names and the strings stay where they are.
    mp_reader_t reader;
    mp_reader_new_mem(&reader, data, length, MP_READER_IS_ROM);
    mp_compiled_module_t compiled = { .context = module };
    mp_raw_code_load(&reader, &compiled);
    mp_obj_t function = mp_make_function_from_proto_fun(compiled.rc, module, NULL);

    // The body can import its own module, as the body of a file.
    mp_obj_dict_store(MP_OBJ_FROM_PTR(&MP_STATE_VM(mp_loaded_modules_dict)), MP_OBJ_NEW_QSTR(name), MP_OBJ_FROM_PTR(module));
    import_t import = { .name = name, .locals = mp_locals_get() };
    nlr_push_jump_callback(&import.callback, cancel_import);
    mp_locals_set(module->module.globals);
    mp_call_function_0(function);
    nlr_pop_jump_callback(false);
    mp_locals_set(import.locals);
}

#endif
