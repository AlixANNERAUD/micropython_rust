// The methods that the file and the socket of a script share.
#include "state.h"
#include "py/runtime.h"
#include "py/smallint.h"
#include "py/stream.h"

#if MICROPYTHON_FEATURE_FILES || MICROPYTHON_FEATURE_SOCKET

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
MP_DEFINE_CONST_FUN_OBJ_VAR_BETWEEN(micropython_read_object, 1, 2, read_size);

static mp_obj_t read_line(size_t count, const mp_obj_t *arguments) {
    return with_size(&mp_stream_unbuffered_readline_obj, count, arguments);
}
MP_DEFINE_CONST_FUN_OBJ_VAR_BETWEEN(micropython_read_line_object, 1, 2, read_line);

#endif
