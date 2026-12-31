// The module `os`. It exists if a feature gives it a function, and each function exists with its
// feature.
#include "state.h"
#include "py/objstr.h"
#include "py/runtime.h"
#include "py/smallint.h"

#if MICROPYTHON_FEATURE_RANDOM || MICROPYTHON_FEATURE_ENVIRONMENT || MICROPYTHON_FEATURE_FILES

#if MICROPYTHON_FEATURE_RANDOM

static mp_obj_t os_urandom(mp_obj_t size_in) {
    mp_int_t size = mp_obj_get_int(size_in);
    if (size < 0) {
        mp_raise_ValueError(NULL);
    }
    // The heap clears each new block.
    vstr_t bytes;
    vstr_init_len(&bytes, size);
    micropython_random((uint8_t *)bytes.buf, size);
    return mp_obj_new_bytes_from_vstr(&bytes);
}
static MP_DEFINE_CONST_FUN_OBJ_1(os_urandom_obj, os_urandom);

#endif

#if MICROPYTHON_FEATURE_ENVIRONMENT

// `getenv(name, default=None)`.
static mp_obj_t os_getenv(size_t count, const mp_obj_t *arguments) {
    size_t name_length;
    const char *name = mp_obj_str_get_data(arguments[0], &name_length);
    size_t length;
    const uint8_t *value = micropython_state.functions->environment_variable(
        micropython_state.host, (const uint8_t *)name, name_length, &length);
    if (value == NULL) {
        return count > 1 ? arguments[1] : mp_const_none;
    }
    return mp_obj_new_str((const char *)value, length);
}
static MP_DEFINE_CONST_FUN_OBJ_VAR_BETWEEN(os_getenv_obj, 1, 2, os_getenv);

#endif

#if MICROPYTHON_FEATURE_FILES

// The types of `stat`, as in `st_mode`.
#define MODE_DIRECTORY (0x4000)
#define MODE_FILE (0x8000)

static void check(int32_t result) {
    if (result < 0) {
        mp_raise_OSError(micropython_error_number(result));
    }
}

static mp_obj_t mode_object(int32_t kind) {
    return MP_OBJ_NEW_SMALL_INT(kind == MICROPYTHON_PATH_DIRECTORY ? MODE_DIRECTORY : MODE_FILE);
}

// Without `big-integers`, a number that is not a small integer raises `OverflowError`.
static mp_obj_t number(uint64_t value) {
    return value <= (uint64_t)MP_SMALL_INT_MAX ? MP_OBJ_NEW_SMALL_INT(value) : mp_obj_new_int_from_ull(value);
}

static mp_obj_t os_stat(mp_obj_t path_in) {
    size_t length;
    const char *path = mp_obj_str_get_data(path_in, &length);
    micropython_status_t status = { 0 };
    check(micropython_status(path, length, &status));
    uint64_t modified = status.modified < 0 ? 0 : status.modified;
    #if MICROPY_LONGINT_IMPL == MICROPY_LONGINT_IMPL_NONE
    // A time that does not fit is not known. A target with 32 bits needs `big-integers`.
    if (modified > (uint64_t)MP_SMALL_INT_MAX) {
        modified = 0;
    }
    #endif
    mp_obj_t time = number(modified);
    mp_obj_t zero = MP_OBJ_NEW_SMALL_INT(0);
    // `st_mode`, `st_ino`, `st_dev`, `st_nlink`, `st_uid`, `st_gid`, `st_size`, `st_atime`, `st_mtime`, `st_ctime`.
    mp_obj_t items[10] = { mode_object(status.kind), zero, zero, zero, zero, zero, number(status.size), time, time, time };
    return mp_obj_new_tuple(MP_ARRAY_SIZE(items), items);
}
static MP_DEFINE_CONST_FUN_OBJ_1(os_stat_obj, os_stat);

typedef int32_t (*path_function_t)(void *host, const uint8_t *path, size_t length);

static mp_obj_t change_path(path_function_t function, mp_obj_t path_in) {
    size_t length;
    const char *path = mp_obj_str_get_data(path_in, &length);
    int32_t result;
    do {
        result = function(micropython_state.host, (const uint8_t *)path, length);
    } while (micropython_wait_for_host(result));
    check(result);
    return mp_const_none;
}

static mp_obj_t os_mkdir(mp_obj_t path) {
    return change_path(micropython_state.functions->create_directory, path);
}
static MP_DEFINE_CONST_FUN_OBJ_1(os_mkdir_obj, os_mkdir);

static mp_obj_t os_remove(mp_obj_t path) {
    return change_path(micropython_state.functions->remove_file, path);
}
static MP_DEFINE_CONST_FUN_OBJ_1(os_remove_obj, os_remove);

static mp_obj_t os_rmdir(mp_obj_t path) {
    return change_path(micropython_state.functions->remove_directory, path);
}
static MP_DEFINE_CONST_FUN_OBJ_1(os_rmdir_obj, os_rmdir);

static mp_obj_t os_rename(mp_obj_t from_in, mp_obj_t to_in) {
    size_t from_length;
    const char *from = mp_obj_str_get_data(from_in, &from_length);
    size_t to_length;
    const char *to = mp_obj_str_get_data(to_in, &to_length);
    int32_t result;
    do {
        result = HOST(rename, (const uint8_t *)from, from_length, (const uint8_t *)to, to_length);
    } while (micropython_wait_for_host(result));
    check(result);
    return mp_const_none;
}
static MP_DEFINE_CONST_FUN_OBJ_2(os_rename_obj, os_rename);

#endif

static const mp_rom_map_elem_t os_globals_table[] = {
    { MP_ROM_QSTR(MP_QSTR___name__), MP_ROM_QSTR(MP_QSTR_os) },
    #if MICROPYTHON_FEATURE_RANDOM
    { MP_ROM_QSTR(MP_QSTR_urandom), MP_ROM_PTR(&os_urandom_obj) },
    #endif
    #if MICROPYTHON_FEATURE_ENVIRONMENT
    { MP_ROM_QSTR(MP_QSTR_getenv), MP_ROM_PTR(&os_getenv_obj) },
    #endif
    #if MICROPYTHON_FEATURE_FILES
    { MP_ROM_QSTR(MP_QSTR_stat), MP_ROM_PTR(&os_stat_obj) },
    { MP_ROM_QSTR(MP_QSTR_mkdir), MP_ROM_PTR(&os_mkdir_obj) },
    { MP_ROM_QSTR(MP_QSTR_remove), MP_ROM_PTR(&os_remove_obj) },
    { MP_ROM_QSTR(MP_QSTR_rmdir), MP_ROM_PTR(&os_rmdir_obj) },
    { MP_ROM_QSTR(MP_QSTR_rename), MP_ROM_PTR(&os_rename_obj) },
    #endif
};
static MP_DEFINE_CONST_DICT(os_globals, os_globals_table);

const mp_obj_module_t micropython_module_os = {
    .base = { &mp_type_module },
    .globals = (mp_obj_dict_t *)&os_globals,
};

MP_REGISTER_EXTENSIBLE_MODULE(MP_QSTR_os, micropython_module_os);

#endif
