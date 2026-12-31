// The module `os`. It exists if a feature gives it a function, and each function exists with its
// feature.
#include "state.h"
#include "py/mperrno.h"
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

// The longest name of an entry of a directory, in bytes.
#define NAME_SIZE (256)
// The types of `stat` and `ilistdir`, as in `st_mode`.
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
    int32_t kind;
    do {
        kind = HOST(status, (const uint8_t *)path, length, &status);
    } while (micropython_wait_in_script(kind));
    check(kind);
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
    mp_obj_t items[10] = { mode_object(kind), zero, zero, zero, zero, zero, number(status.size), time, time, time };
    return mp_obj_new_tuple(MP_ARRAY_SIZE(items), items);
}
static MP_DEFINE_CONST_FUN_OBJ_1(os_stat_obj, os_stat);

// A stop ends the wait, and the directory then stays in `file_open` for the outermost entry.
// An interrupt waits until the host closed the directory.
static int32_t close_directory(void) {
    int32_t result;
    do {
        result = HOST(close, micropython_state.file);
    } while (micropython_wait_for_host(result));
    micropython_state.file_open = false;
    return result;
}

// Read all entries of the directory and close it. With `details`, each item is `(name, type, 0)`, as
// `ilistdir` of MicroPython gives it, and not only the name. The directory uses `file` and `file_open`, so the
// outermost entry closes it after a stop, which runs no code of this function.
static mp_obj_t list_directory(size_t count, const mp_obj_t *arguments, bool details) {
    const char *path = ".";
    size_t path_length = 1;
    if (count > 0) {
        path = mp_obj_str_get_data(arguments[0], &path_length);
    }
    mp_obj_t list = mp_obj_new_list(0, NULL);
    // UPSTREAM(#10): a failed `import` can leave its file open.
    micropython_close_file();
    int32_t result;
    do {
        result = HOST(open_directory, (const uint8_t *)path, path_length, &micropython_state.file);
    } while (micropython_wait_in_script(result));
    check(result);
    micropython_state.file_open = true;
    nlr_buf_t nlr;
    if (nlr_push(&nlr) != 0) {
        close_directory();
        nlr_jump(nlr.ret_val);
    }
    uint8_t name[NAME_SIZE] = { 0 };
    for (;;) {
        int32_t kind = 0;
        do {
            result = HOST(next_entry, micropython_state.file, name, sizeof(name), &kind);
        } while (micropython_wait_in_script(result));
        // A directory can have no end, and no bytecode runs here.
        micropython_poll();
        micropython_raise_interrupt();
        if (result == 0) {
            break;
        }
        check(result > (int32_t)sizeof(name) ? -MP_EIO : result);
        mp_obj_t item = mp_obj_new_str((const char *)name, result);
        if (details) {
            mp_obj_t items[3] = { item, mode_object(kind), MP_OBJ_NEW_SMALL_INT(0) };
            item = mp_obj_new_tuple(MP_ARRAY_SIZE(items), items);
        }
        mp_obj_list_append(list, item);
    }
    result = close_directory();
    nlr_pop();
    micropython_raise_interrupt();
    check(result);
    return list;
}

static mp_obj_t os_listdir(size_t count, const mp_obj_t *arguments) {
    return list_directory(count, arguments, false);
}
static MP_DEFINE_CONST_FUN_OBJ_VAR_BETWEEN(os_listdir_obj, 0, 1, os_listdir);

static mp_obj_t os_ilistdir(size_t count, const mp_obj_t *arguments) {
    return mp_getiter(list_directory(count, arguments, true), NULL);
}
static MP_DEFINE_CONST_FUN_OBJ_VAR_BETWEEN(os_ilistdir_obj, 0, 1, os_ilistdir);

// `other_in` is the new path of `rename`, and MP_OBJ_NULL for the other operations.
static mp_obj_t change_path(int32_t operation, mp_obj_t path_in, mp_obj_t other_in) {
    size_t length;
    const char *path = mp_obj_str_get_data(path_in, &length);
    const char *other = NULL;
    size_t other_length = 0;
    if (other_in != MP_OBJ_NULL) {
        other = mp_obj_str_get_data(other_in, &other_length);
    }
    int32_t result;
    do {
        result = HOST(change_path, operation, (const uint8_t *)path, length, (const uint8_t *)other, other_length);
    } while (micropython_wait_in_script(result));
    check(result);
    return mp_const_none;
}

static mp_obj_t os_mkdir(mp_obj_t path) {
    return change_path(MICROPYTHON_CHANGE_CREATE_DIRECTORY, path, MP_OBJ_NULL);
}
static MP_DEFINE_CONST_FUN_OBJ_1(os_mkdir_obj, os_mkdir);

static mp_obj_t os_remove(mp_obj_t path) {
    return change_path(MICROPYTHON_CHANGE_REMOVE_FILE, path, MP_OBJ_NULL);
}
static MP_DEFINE_CONST_FUN_OBJ_1(os_remove_obj, os_remove);

static mp_obj_t os_rmdir(mp_obj_t path) {
    return change_path(MICROPYTHON_CHANGE_REMOVE_DIRECTORY, path, MP_OBJ_NULL);
}
static MP_DEFINE_CONST_FUN_OBJ_1(os_rmdir_obj, os_rmdir);

static mp_obj_t os_rename(mp_obj_t from, mp_obj_t to) {
    return change_path(MICROPYTHON_CHANGE_RENAME, from, to);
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
    { MP_ROM_QSTR(MP_QSTR_listdir), MP_ROM_PTR(&os_listdir_obj) },
    { MP_ROM_QSTR(MP_QSTR_ilistdir), MP_ROM_PTR(&os_ilistdir_obj) },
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
