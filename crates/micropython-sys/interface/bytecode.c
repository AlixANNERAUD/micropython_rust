// Modules of bytecode that the program gives. Only `micropython_find_module` calls the loader of
// MicroPython (`py/persistentcode.c`), so a script cannot load bytecode.
#include "state.h"

#if MICROPYTHON_FEATURE_BYTECODE

#include "py/builtin.h"
#include "py/cstack.h"
#include "py/objtuple.h"
#include "py/persistentcode.h"
#include "py/runtime.h"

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
// `vm.c`, and it calls this function. `vm.c` uses the type for `bytearray`, which is not there, and for
// `memoryview`, which then refuses a slice as an index.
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
