// The function `open` and the file object of a script, with the feature `files`.
#include "state.h"
#include "py/builtin.h"
#include "py/mperrno.h"
#include "py/runtime.h"
#include "py/smallint.h"
#include "py/stream.h"

#if MICROPYTHON_FEATURE_FILES

#include <string.h>

typedef struct {
    mp_obj_base_t base;
    uint32_t file;
    // The call of `micropython_enter` during which the file was opened. The host can close its files
    // after this call, and the next one can have another host.
    uint32_t run;
    // The bits of `MICROPYTHON_OPEN_*`. 0: the file is closed.
    uint32_t mode;
} file_object_t;

// `stream.c` gives other results for `EAGAIN` and ignores the end of a write, so the functions below
// repeat a call when the host is not ready.
static mp_uint_t stream_result(int32_t result, int *error) {
    if (result < 0) {
        *error = micropython_error_number(result);
        return MP_STREAM_ERROR;
    }
    return result;
}

// `needed` is a bit of the mode, or 0. The host receives no operation that the mode does not permit.
static bool is_open(const file_object_t *self, uint32_t needed, int *error) {
    if (self->mode != 0 && (self->mode & needed) == needed && self->run == micropython_state.run) {
        return true;
    }
    *error = MP_EBADF;
    return false;
}

static mp_uint_t file_read(mp_obj_t object, void *buffer, mp_uint_t size, int *error) {
    file_object_t *self = MP_OBJ_TO_PTR(object);
    if (!is_open(self, MICROPYTHON_OPEN_READ, error)) {
        return MP_STREAM_ERROR;
    }
    // The result of the host has 32 bits.
    size = MIN(size, INT32_MAX);
    int32_t length;
    do {
        length = HOST(read, self->file, buffer, size);
    } while (micropython_wait_in_script(length));
    micropython_poll();
    if (length > 0 && (mp_uint_t)length > size) {
        length = -MP_EIO;
    }
    return stream_result(length, error);
}

static mp_uint_t file_write(mp_obj_t object, const void *data, mp_uint_t size, int *error) {
    file_object_t *self = MP_OBJ_TO_PTR(object);
    if (!is_open(self, MICROPYTHON_OPEN_WRITE, error)) {
        return MP_STREAM_ERROR;
    }
    size = MIN(size, INT32_MAX);
    int32_t length;
    do {
        length = HOST(write_file, self->file, data, size);
    } while (micropython_wait_in_script(length));
    micropython_poll();
    // `stream.c` calls this function only with data. After 0, it stops and raises no exception.
    if (length == 0 || (length > 0 && (mp_uint_t)length > size)) {
        length = -MP_EIO;
    }
    return stream_result(length, error);
}

static int32_t seek(const file_object_t *self, struct mp_stream_seek_t *seek) {
    uint64_t position = 0;
    int32_t result;
    do {
        result = HOST(seek, self->file, seek->offset, seek->whence, &position);
    } while (micropython_wait_in_script(result));
    if (result < 0) {
        return result;
    }
    seek->offset = position;
    return seek->offset < 0 || (uint64_t)seek->offset != position ? -MP_EFBIG : 0;
}

static mp_uint_t file_control(mp_obj_t object, mp_uint_t request, uintptr_t argument, int *error) {
    file_object_t *self = MP_OBJ_TO_PTR(object);
    // A second `close` is not an error.
    if (request == MP_STREAM_CLOSE && self->mode == 0) {
        return 0;
    }
    if (!is_open(self, 0, error)) {
        return MP_STREAM_ERROR;
    }
    int32_t result = -MP_EINVAL;
    if (request == MP_STREAM_CLOSE) {
        // An interrupt waits until the host closed the file.
        bool waited = false;
        while (micropython_wait_for_host(result = HOST(close, self->file))) {
            waited = true;
        }
        self->mode = 0;
        if (waited) {
            micropython_raise_interrupt();
        }
    } else if (request == MP_STREAM_FLUSH) {
        do {
            result = HOST(flush, self->file);
        } while (micropython_wait_in_script(result));
    } else if (request == MP_STREAM_SEEK) {
        struct mp_stream_seek_t *arguments = (struct mp_stream_seek_t *)argument;
        if (arguments->whence >= MP_SEEK_SET && arguments->whence <= MP_SEEK_END) {
            result = seek(self, arguments);
        }
    }
    return stream_result(result, error);
}

// `stream.c` does not check the type of the size of `readline`, and asks for a very large block for a
// negative size. `None` and a negative size are no limit.
static mp_obj_t with_size(const mp_obj_fun_builtin_var_t *function, size_t count, const mp_obj_t *arguments) {
    mp_obj_t values[2] = { arguments[0] };
    if (count > 1) {
        mp_int_t size = arguments[1] == mp_const_none ? -1 : mp_obj_get_int(arguments[1]);
        if (size < 0) {
            count = 1;
        } else {
            values[1] = MP_OBJ_NEW_SMALL_INT(MIN(size, MP_SMALL_INT_MAX));
        }
    }
    return function->fun.var(count, values);
}

static mp_obj_t read_size(size_t count, const mp_obj_t *arguments) {
    return with_size(&mp_stream_read_obj, count, arguments);
}
static MP_DEFINE_CONST_FUN_OBJ_VAR_BETWEEN(read_object, 1, 2, read_size);

static mp_obj_t read_line(size_t count, const mp_obj_t *arguments) {
    return with_size(&mp_stream_unbuffered_readline_obj, count, arguments);
}
static MP_DEFINE_CONST_FUN_OBJ_VAR_BETWEEN(read_line_object, 1, 2, read_line);

static const mp_rom_map_elem_t file_names_table[] = {
    { MP_ROM_QSTR(MP_QSTR_read), MP_ROM_PTR(&read_object) },
    { MP_ROM_QSTR(MP_QSTR_readinto), MP_ROM_PTR(&mp_stream_readinto_obj) },
    { MP_ROM_QSTR(MP_QSTR_readline), MP_ROM_PTR(&read_line_object) },
    { MP_ROM_QSTR(MP_QSTR_readlines), MP_ROM_PTR(&mp_stream_unbuffered_readlines_obj) },
    { MP_ROM_QSTR(MP_QSTR_write), MP_ROM_PTR(&mp_stream_write_obj) },
    { MP_ROM_QSTR(MP_QSTR_seek), MP_ROM_PTR(&mp_stream_seek_obj) },
    { MP_ROM_QSTR(MP_QSTR_tell), MP_ROM_PTR(&mp_stream_tell_obj) },
    { MP_ROM_QSTR(MP_QSTR_flush), MP_ROM_PTR(&mp_stream_flush_obj) },
    { MP_ROM_QSTR(MP_QSTR_close), MP_ROM_PTR(&mp_stream_close_obj) },
    { MP_ROM_QSTR(MP_QSTR___enter__), MP_ROM_PTR(&mp_identity_obj) },
    { MP_ROM_QSTR(MP_QSTR___exit__), MP_ROM_PTR(&mp_stream___exit___obj) },
};
static MP_DEFINE_CONST_DICT(file_names, file_names_table);

static const mp_stream_p_t binary_protocol = {
    .read = file_read,
    .write = file_write,
    .ioctl = file_control,
};

static const mp_stream_p_t text_protocol = {
    .read = file_read,
    .write = file_write,
    .ioctl = file_control,
    .is_text = true,
};

static MP_DEFINE_CONST_OBJ_TYPE(
    binary_type, MP_QSTR_FileIO, MP_TYPE_FLAG_ITER_IS_STREAM,
    protocol, &binary_protocol,
    locals_dict, &file_names
    );

static MP_DEFINE_CONST_OBJ_TYPE(
    text_type, MP_QSTR_TextIOWrapper, MP_TYPE_FLAG_ITER_IS_STREAM,
    protocol, &text_protocol,
    locals_dict, &file_names
    );

// Read a mode such as `rb+`: one letter of `rwax`, at most one of `bt` and at most one `+`.
static uint32_t read_mode(mp_obj_t text, bool *binary) {
    size_t length;
    const char *data = mp_obj_str_get_data(text, &length);
    uint32_t mode = 0;
    char kind = 0;
    bool update = false;
    for (size_t i = 0; i < length; ++i) {
        uint32_t action = 0;
        switch (data[i]) {
            case 'r':
                action = MICROPYTHON_OPEN_READ;
                break;
            case 'w':
                action = MICROPYTHON_OPEN_WRITE | MICROPYTHON_OPEN_CREATE | MICROPYTHON_OPEN_TRUNCATE;
                break;
            case 'a':
                action = MICROPYTHON_OPEN_WRITE | MICROPYTHON_OPEN_CREATE | MICROPYTHON_OPEN_APPEND;
                break;
            case 'x':
                action = MICROPYTHON_OPEN_WRITE | MICROPYTHON_OPEN_CREATE | MICROPYTHON_OPEN_CREATE_NEW;
                break;
            case 'b':
            case 't':
                if (kind != 0) {
                    goto invalid;
                }
                kind = data[i];
                continue;
            case '+':
                if (update) {
                    goto invalid;
                }
                update = true;
                continue;
        }
        if (action == 0 || mode != 0) {
            goto invalid;
        }
        mode = action;
    }
    if (mode == 0) {
        goto invalid;
    }
    *binary = kind == 'b';
    return update ? mode | MICROPYTHON_OPEN_READ | MICROPYTHON_OPEN_WRITE : mode;

invalid:
    mp_raise_ValueError(MP_ERROR_TEXT("invalid mode"));
}

mp_obj_t mp_builtin_open(size_t count, const mp_obj_t *arguments, mp_map_t *keywords) {
    enum { FILE, MODE, ENCODING };
    static const mp_arg_t allowed[] = {
        { MP_QSTR_file, MP_ARG_OBJ | MP_ARG_REQUIRED, { .u_rom_obj = MP_ROM_NONE } },
        { MP_QSTR_mode, MP_ARG_OBJ, { .u_rom_obj = MP_ROM_QSTR(MP_QSTR_r) } },
        { MP_QSTR_encoding, MP_ARG_OBJ | MP_ARG_KW_ONLY, { .u_rom_obj = MP_ROM_NONE } },
    };
    mp_arg_val_t values[MP_ARRAY_SIZE(allowed)];
    mp_arg_parse_all(count, arguments, keywords, MP_ARRAY_SIZE(allowed), allowed, values);
    if (values[ENCODING].u_obj != mp_const_none) {
        const char *encoding = mp_obj_str_get_str(values[ENCODING].u_obj);
        if (strcmp(encoding, "utf-8") != 0 && strcmp(encoding, "UTF-8") != 0) {
            mp_raise_ValueError(MP_ERROR_TEXT("encoding must be utf-8"));
        }
    }
    bool binary;
    uint32_t mode = read_mode(values[MODE].u_obj, &binary);
    size_t length;
    const char *path = mp_obj_str_get_data(values[FILE].u_obj, &length);

    // Allocate the object first: a full heap then loses no open file.
    file_object_t *self = mp_obj_malloc(file_object_t, binary ? &binary_type : &text_type);
    self->run = micropython_state.run;
    self->mode = 0;
    int32_t result;
    do {
        result = HOST(open, (const uint8_t *)path, length, mode, &self->file);
    } while (micropython_wait_in_script(result));
    if (result < 0) {
        mp_raise_OSError_with_filename(micropython_error_number(result), path);
    }
    self->mode = mode;
    return MP_OBJ_FROM_PTR(self);
}
// The parser of the arguments checks that there is a path, also as `file=`.
MP_DEFINE_CONST_FUN_OBJ_KW(mp_builtin_open_obj, 0, mp_builtin_open);

#endif
