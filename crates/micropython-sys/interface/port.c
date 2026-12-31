// The functions that MicroPython expects from a port. They call the Rust program.
#include <string.h>

#include "state.h"
#include "py/builtin.h"
#include "py/cstack.h"
#include "py/lexer.h"
#include "py/mperrno.h"
#include "py/mphal.h"
#include "py/objfun.h"
#include "py/reader.h"
#include "py/runtime.h"

micropython_state_t micropython_state;

// Each entry from Rust sets a jump point first, so nothing can call this function.
MP_NORETURN void nlr_jump_fail(void *value) {
    (void)value;
    __builtin_trap();
}

MP_NORETURN void micropython_abort(void) {
    micropython_state.aborting = true;
    nlr_jump_abort();
}

// UPSTREAM(#62): some places of MicroPython keep the number of a name in 16 bits: the name of each
// function and class, and with `bytecode` each name in the code. A larger number would there become
// another name. Thus no name has a larger number. The tests with `collect-always` have a small limit,
// because the time to add a name increases with the number of names.
#if MICROPYTHON_FEATURE_COLLECT_ALWAYS
#define LARGEST_NAME (5000)
#else
#define LARGEST_NAME (UINT16_MAX)
#endif

// Refuse a new name before MicroPython adds it. A name that exists has a permitted number.
static void check_name(const char *text, size_t length) {
    const qstr_pool_t *pool = MP_STATE_VM(last_pool);
    if (pool->total_prev_len + pool->len > LARGEST_NAME && qstr_find_strn(text, length) == MP_QSTRnull) {
        mp_raise_msg(&mp_type_RuntimeError, MP_ERROR_TEXT("too many names"));
    }
}

// The build script gives the names `micropython_add_...` to the functions of `qstr.c`.
qstr micropython_add_name(const char *text, size_t length);
qstr qstr_from_strn(const char *text, size_t length) {
    check_name(text, length);
    return micropython_add_name(text, length);
}

qstr qstr_from_str(const char *text) {
    return qstr_from_strn(text, strlen(text));
}

#if MICROPYTHON_FEATURE_BYTECODE
// The text of this name stays in the bytecode.
qstr micropython_add_static_name(const char *text, size_t length);
qstr qstr_from_strn_static(const char *text, size_t length);
qstr qstr_from_strn_static(const char *text, size_t length) {
    check_name(text, length);
    return micropython_add_static_name(text, length);
}
#endif

// Raise an exception if the stack has no space for `size` bytes.
size_t micropython_check_stack(size_t size) {
    mp_uint_t usage = mp_cstack_usage();
    size_t limit = MP_STATE_THREAD(stack_limit);
    if (usage >= limit || size >= limit - usage) {
        mp_raise_recursion_depth();
    }
    return size;
}

// The interrupt needs no heap. The collector finds the traceback, because the object is a root.
MP_REGISTER_ROOT_POINTER(mp_obj_exception_t micropython_keyboard_interrupt);

void micropython_raise_interrupt(void) {
    if (micropython_state.keyboard_interrupt) {
        micropython_state.keyboard_interrupt = false;
        // The traceback starts here, and not when `poll` asks for the interrupt: until then, the object
        // can be the exception of an earlier interrupt, on its way through the `finally` blocks.
        mp_obj_exception_t *exception = &MP_STATE_VM(micropython_keyboard_interrupt);
        exception->base.type = &mp_type_KeyboardInterrupt;
        exception->traceback_data = NULL;
        exception->args = (mp_obj_tuple_t *)&mp_const_empty_tuple_obj;
        nlr_raise(MP_OBJ_FROM_PTR(exception));
    }
}

static void check_poll(void) {
    int32_t control = HOST(poll);
    if (control == MICROPYTHON_STOP) {
        micropython_abort();
    }
    micropython_state.keyboard_interrupt |= control == MICROPYTHON_INTERRUPT;
}

// `print` and the parser call this function while they hold objects, so it raises no exception.
void micropython_poll(void) {
    if (++micropython_state.poll_count >= micropython_state.poll_interval) {
        micropython_state.poll_count = 0;
        check_poll();
    }
}

void micropython_poll_jump(bool back) {
    micropython_poll();
    if (back) {
        micropython_raise_interrupt();
    }
}

void micropython_poll_start(const mp_obj_fun_bc_t *function) {
    micropython_poll();
    if (micropython_state.keyboard_interrupt && function != NULL) {
        qstr name = mp_obj_fun_bc_get_name(function);
        if (name != MP_QSTR___exit__ && name != MP_QSTR___aexit__) {
            micropython_raise_interrupt();
        }
    }
}

void micropython_write(const char *text, size_t length) {
    HOST(write, (const uint8_t *)text, length);
    micropython_poll();
}

bool micropython_wait_for_host(int32_t result) {
    if (result != -MP_EAGAIN) {
        return false;
    }
    check_poll();
    return true;
}

bool micropython_wait_in_script(int32_t result) {
    bool again = micropython_wait_for_host(result);
    if (again) {
        micropython_raise_interrupt();
    }
    return again;
}

int32_t micropython_error_number(int32_t result) {
    // The negation of INT32_MIN does not fit.
    return result == INT32_MIN ? MP_EIO : -result;
}

mp_obj_t micropython_import(size_t count, const mp_obj_t *arguments) {
    micropython_forget_incomplete_modules();
    return mp_builtin___import___default(count, arguments);
}

#if MICROPY_ENABLE_EXTERNAL_IMPORT || MICROPYTHON_FEATURE_FILES

// This function runs after an abort or an exception, so it does not wait for the host.
void micropython_close_file(void) {
    if (micropython_state.file_open) {
        micropython_state.file_open = false;
        HOST(close, micropython_state.file);
    }
}

#endif

#if MICROPYTHON_FEATURE_RANDOM

void micropython_random(uint8_t *buffer, size_t length) {
    int32_t result;
    do {
        result = HOST(random, buffer, length);
    } while (micropython_wait_in_script(result));
    if (result < 0) {
        mp_raise_OSError(micropython_error_number(result));
    }
}

#endif

#if MICROPY_ENABLE_EXTERNAL_IMPORT

// The number of bytes that one call of `read` asks for. The block is in the MicroPython heap
// while the parser reads a file.
#define FILE_BLOCK_SIZE (64)

typedef struct {
    uint8_t position;
    uint8_t length;
    bool end;
    uint8_t data[FILE_BLOCK_SIZE];
} file_reader_t;

// Read bytes into the free part of the block.
static void read_block(file_reader_t *reader) {
    int32_t space = FILE_BLOCK_SIZE - reader->length;
    int32_t length;
    do {
        length = HOST(read, micropython_state.file, reader->data + reader->length, space);
    } while (micropython_wait_for_host(length));
    if (length < 0 || length > space) {
        mp_raise_OSError(length < 0 ? micropython_error_number(length) : MP_EIO);
    }
    reader->length += length;
    reader->end = length == 0;
    // No bytecode runs while the parser reads a file, and the file can have no end.
    micropython_poll();
}

static mp_uint_t file_read_byte(void *data) {
    file_reader_t *reader = data;
    if (reader->position == reader->length && !reader->end) {
        reader->position = 0;
        reader->length = 0;
        read_block(reader);
    }
    return reader->position == reader->length ? MP_READER_EOF : reader->data[reader->position++];
}

static void file_close(void *data) {
    // During an abort, do not wait. `file_open` stays true, and the outermost entry closes the file.
    if (!micropython_state.aborting) {
        while (micropython_wait_for_host(HOST(close, micropython_state.file))) {
        }
        micropython_state.file_open = false;
    }
    m_del_obj(file_reader_t, data);
}

// The parser reads the complete file and closes it before the script runs, so one open file
// is sufficient.
//
// UPSTREAM(#10): `mp_lexer_new` can raise before the parser owns the reader, and then
// nothing closes the reader. `file_open` tells that the file is still open: the next call of this
// function closes it, or the outermost entry. Remove `file_open` when MicroPython closes the
// reader after each exception.
mp_lexer_t *mp_lexer_new_from_file(qstr name) {
    file_reader_t *reader = m_new0(file_reader_t, 1);
    micropython_close_file();
    size_t length;
    const byte *path = qstr_data(name, &length);
    int32_t error;
    do {
        error = HOST(open, path, length, MICROPYTHON_OPEN_READ, &micropython_state.file);
    } while (micropython_wait_for_host(error));
    if (error < 0) {
        mp_raise_OSError_with_filename(micropython_error_number(error), (const char *)path);
    }
    micropython_state.file_open = true;
    // Skip a UTF-8 byte order mark. One call of `read` can give less than its three bytes.
    while (reader->length < 3 && !reader->end) {
        read_block(reader);
    }
    if (memcmp(reader->data, "\xEF\xBB\xBF", 3) == 0) {
        reader->position = 3;
    }
    return mp_lexer_new(name, (mp_reader_t) { reader, file_read_byte, file_close });
}

mp_import_stat_t mp_import_stat(const char *path) {
    int32_t kind;
    do {
        kind = HOST(status, (const uint8_t *)path, strlen(path), NULL);
    } while (micropython_wait_for_host(kind));
    switch (kind) {
        case MICROPYTHON_PATH_DIRECTORY:
            return MP_IMPORT_STAT_DIR;
        case MICROPYTHON_PATH_FILE:
            return MP_IMPORT_STAT_FILE;
        default:
            return MP_IMPORT_STAT_NO_EXIST;
    }
}

#endif

#if MICROPY_PY_IO && !MICROPYTHON_FEATURE_FILES

// `json` needs the `io` module, and that module needs this function. `files.c` has the other one.
mp_obj_t mp_builtin_open(size_t count, const mp_obj_t *arguments, mp_map_t *keywords) {
    (void)count;
    (void)arguments;
    (void)keywords;
    mp_raise_OSError(MP_EOPNOTSUPP);
}
MP_DEFINE_CONST_FUN_OBJ_KW(mp_builtin_open_obj, 0, mp_builtin_open);

#endif

#if MICROPY_PY_BUILTINS_INPUT

#include "shared/readline/readline.h"

int micropython_read_line(vstr_t *line, const char *prompt) {
    (void)prompt;
    for (;;) {
        micropython_raise_interrupt();
        int32_t byte = HOST(read_input);
        if (micropython_wait_for_host(byte)) {
            continue;
        }
        if (byte < 0) {
            return CHAR_CTRL_D;
        }
        // The end of a line is `\n`, `\r` or `\r\n`. After a `\r`, do not wait for a `\n`: a terminal
        // can send no other byte. The next call ignores the `\n`.
        bool ignore = byte == '\n' && micropython_state.after_return;
        micropython_state.after_return = byte == '\r';
        if (ignore) {
            continue;
        }
        if (byte == '\n' || byte == '\r') {
            return 0;
        }
        vstr_add_byte(line, byte);
        micropython_poll();
    }
}

#endif

#if MICROPY_PY_TIME

static void sleep_microseconds(uint64_t microseconds) {
    uint64_t start = HOST(monotonic);
    uint64_t requested = 0;
    uint64_t passed = 0;
    // The host asked for the interrupt before the sleep, for example during a `print`.
    micropython_raise_interrupt();
    do {
        uint32_t slice = MIN(microseconds - passed, micropython_state.sleep_interval);
        HOST(sleep, slice);
        requested += slice;
        check_poll();
        micropython_raise_interrupt();
        // A host can have no clock. The requested time also counts until a clock with long steps moves.
        uint64_t now = HOST(monotonic);
        passed = now > start ? now - start : requested;
    } while (passed < microseconds);
}

void mp_hal_delay_us(mp_uint_t microseconds) {
    sleep_microseconds(microseconds);
}

void mp_hal_delay_ms(mp_uint_t milliseconds) {
    sleep_microseconds((uint64_t)milliseconds * 1000);
}

void mp_time_sleep(mp_obj_t seconds) {
    #if MICROPY_PY_BUILTINS_FLOAT
    mp_float_t value = mp_obj_get_float(seconds);
    // About 30 years. This is false for a value that is not a number.
    bool valid = value >= 0 && value < MICROPY_FLOAT_CONST(1e9);
    #else
    mp_int_t value = mp_obj_get_int(seconds);
    bool valid = value >= 0;
    #endif
    if (!valid) {
        mp_raise_ValueError(MP_ERROR_TEXT("invalid sleep time"));
    }
    #if MICROPY_PY_BUILTINS_FLOAT
    sleep_microseconds((uint64_t)(value * MICROPY_FLOAT_CONST(1e6)));
    #else
    sleep_microseconds((uint64_t)value * 1000000);
    #endif
}

mp_uint_t mp_hal_ticks_us(void) {
    return HOST(monotonic);
}

mp_uint_t mp_hal_ticks_ms(void) {
    return HOST(monotonic) / 1000;
}

mp_uint_t mp_hal_ticks_cpu(void) {
    return mp_hal_ticks_us();
}

#if MICROPY_PY_TIME_TIME_TIME_NS

static uint64_t wall_clock(void) {
    int64_t seconds = HOST(wall_clock);
    if (seconds < 0) {
        mp_raise_OSError(MP_ENODEV);
    }
    return seconds;
}

mp_obj_t mp_time_time_get(void) {
    return mp_obj_new_int_from_ull(wall_clock());
}

uint64_t mp_hal_time_ns(void) {
    return wall_clock() * 1000000000;
}

#endif

#endif
