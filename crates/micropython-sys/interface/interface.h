// The C interface that Rust uses. No type of MicroPython appears here.
#pragma once

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

// A reference to a Python object that the garbage collector can find.
typedef struct _micropython_cell_t micropython_cell_t;

// The status of each function that has a `result`. These functions always write `*result`:
//   - OK: the object, or NULL if the function gives no object.
//   - EXCEPTION and EXIT: the exception. EXIT is `SystemExit`.
//   - MEMORY: the place of the error for `micropython_place_name` and `micropython_place_line`, or NULL.
//     The cell holds no object, so give it to no other function but `micropython_release`.
//   - STACK and ABORT: NULL.
// Give each cell back to `micropython_release`, or let `micropython_leave` remove it.
// These functions can call Python code and the functions of `micropython_functions_t`. Call
// them only between `micropython_enter` and `micropython_leave`.
enum {
    MICROPYTHON_OK = 0,
    MICROPYTHON_EXCEPTION = 1,
    MICROPYTHON_EXIT = 2,
    MICROPYTHON_MEMORY = 3,
    MICROPYTHON_STACK = 4,
    MICROPYTHON_ABORT = 5,
};

enum { MICROPYTHON_NONE, MICROPYTHON_FALSE, MICROPYTHON_TRUE };
enum { MICROPYTHON_LIST, MICROPYTHON_DICTIONARY };
// PRINT_EXCEPTION is the type and the message.
enum { MICROPYTHON_PRINT_STRING, MICROPYTHON_PRINT_REPRESENTATION, MICROPYTHON_PRINT_EXCEPTION, MICROPYTHON_PRINT_TRACEBACK };
enum { MICROPYTHON_PATH_DIRECTORY, MICROPYTHON_PATH_FILE };
// The bits of the mode of `open`. CREATE_NEW: the file must not exist.
enum {
    MICROPYTHON_OPEN_READ = 1,
    MICROPYTHON_OPEN_WRITE = 2,
    MICROPYTHON_OPEN_APPEND = 4,
    MICROPYTHON_OPEN_CREATE = 8,
    MICROPYTHON_OPEN_CREATE_NEW = 16,
    MICROPYTHON_OPEN_TRUNCATE = 32,
};
// The operations of `socket`.
enum {
    MICROPYTHON_SOCKET_OPEN,
    MICROPYTHON_SOCKET_CONNECT,
    MICROPYTHON_SOCKET_SEND,
    MICROPYTHON_SOCKET_RECEIVE,
    MICROPYTHON_SOCKET_CLOSE,
    MICROPYTHON_SOCKET_BIND,
    MICROPYTHON_SOCKET_LISTEN,
    MICROPYTHON_SOCKET_ACCEPT,
    MICROPYTHON_SOCKET_SEND_TO,
    MICROPYTHON_SOCKET_RECEIVE_FROM,
};
// The kinds of socket.
enum { MICROPYTHON_SOCKET_STREAM = 1, MICROPYTHON_SOCKET_DATAGRAM = 2 };
// The results of `poll`.
enum { MICROPYTHON_CONTINUE, MICROPYTHON_INTERRUPT, MICROPYTHON_STOP };
enum {
    MICROPYTHON_BASE_EXCEPTION,
    MICROPYTHON_ATTRIBUTE_ERROR,
    MICROPYTHON_IMPORT_ERROR,
    MICROPYTHON_INDEX_ERROR,
    MICROPYTHON_KEY_ERROR,
    MICROPYTHON_NAME_ERROR,
    MICROPYTHON_NOT_IMPLEMENTED_ERROR,
    MICROPYTHON_OS_ERROR,
    MICROPYTHON_OVERFLOW_ERROR,
    MICROPYTHON_RUNTIME_ERROR,
    MICROPYTHON_SYNTAX_ERROR,
    MICROPYTHON_TYPE_ERROR,
    MICROPYTHON_VALUE_ERROR,
    MICROPYTHON_STOP_ITERATION,
};
// The kind of module that `module` gives.
enum { MICROPYTHON_MODULE_NONE, MICROPYTHON_MODULE_RUST, MICROPYTHON_MODULE_BYTECODE };

// What `status` writes: the size of a file, and the time of its last change in seconds since 1970, or a
// negative number if the time is not known.
typedef struct {
    uint64_t size;
    int64_t modified;
} micropython_status_t;

// The operations of `change_path`.
enum {
    MICROPYTHON_CHANGE_CREATE_DIRECTORY,
    MICROPYTHON_CHANGE_REMOVE_FILE,
    MICROPYTHON_CHANGE_REMOVE_DIRECTORY,
    MICROPYTHON_CHANGE_RENAME,
};

// One operation on a socket. Each operation uses only its members.
typedef struct {
    int32_t operation;
    // The number of the socket. `OPEN` and `ACCEPT` write the number of the new one.
    uint32_t socket;
    // The kind of `OPEN`, the backlog of `LISTEN`, or the port of `CONNECT`, `BIND` and `SEND_TO`.
    uint32_t value;
    // The host of `CONNECT`, `BIND` and `SEND_TO`. It can be other bytes than UTF-8.
    const char *host;
    size_t host_length;
    // `SEND` and `SEND_TO` read these bytes, and `RECEIVE` and `RECEIVE_FROM` write them.
    uint8_t *data;
    size_t length;
    // `ACCEPT` and `RECEIVE_FROM` write the address of the other side here: its 4 or 16 bytes, their number and its
    // port.
    uint8_t peer[16];
    uint8_t peer_length;
    uint16_t peer_port;
} micropython_socket_request_t;

// The functions that the Rust program supplies. None of them unwinds. Only `call` and
// `lookup` can call this interface. During the other functions, and during `write` of
// `micropython_print`, each function with a `result` returns STACK: MicroPython holds objects that
// a script could free.
typedef struct {
    void (*write)(void *host, const uint8_t *text, size_t length);
    // The next byte of the input, or -1 at the end. After `-EAGAIN`, the interpreter calls `poll`, then it
    // calls the function again.
    int32_t (*read_input)(void *host);
    // The functions for files return a negative error number on failure. After `EAGAIN`, the interpreter
    // calls `poll`, then it calls the function again. After an interrupt or a stop, it does not repeat the
    // call, and the next call can have other arguments.
    // It repeats `close` and the calls of an `import` after an interrupt.
    //
    // `status` returns one of the `MICROPYTHON_PATH_*` constants. If `status` is not NULL, it also writes
    // `*status`.
    int32_t (*status)(void *host, const uint8_t *path, size_t length, micropython_status_t *status);
    // On success, `open` writes the number of the file.
    int32_t (*open)(void *host, const uint8_t *path, size_t length, uint32_t mode, uint32_t *file);
    // `read` returns the number of bytes, and 0 at the end of the file.
    int32_t (*read)(void *host, uint32_t file, uint8_t *buffer, size_t length);
    int32_t (*close)(void *host, uint32_t file);
    // Only the feature `files` calls the next three functions. They are always here, because a program can
    // turn on the feature for this crate only.
    // `write_file` returns the number of bytes.
    int32_t (*write_file)(void *host, uint32_t file, const uint8_t *data, size_t length);
    // `origin` is 0 for the start of the file, 1 for the present position, 2 for the end. On success,
    // `seek` writes the new position.
    int32_t (*seek)(void *host, uint32_t file, int64_t offset, int32_t origin, uint64_t *position);
    int32_t (*flush)(void *host, uint32_t file);
    // As the three functions above, only `files` calls the next three. `open_directory` writes the number of
    // the directory, and `close` closes it.
    int32_t (*open_directory)(void *host, const uint8_t *path, size_t length, uint32_t *directory);
    // `next_entry` writes a name and its `MICROPYTHON_PATH_*` constant, and returns the length of the name,
    // or 0 at the end.
    int32_t (*next_entry)(void *host, uint32_t directory, uint8_t *name, size_t length, int32_t *kind);
    // `change_path` does one of the `MICROPYTHON_CHANGE_*` operations. Only `MICROPYTHON_CHANGE_RENAME`
    // has a second path.
    int32_t (*change_path)(void *host, int32_t operation, const uint8_t *path, size_t length, const uint8_t *other_path, size_t other_length);
    // Microseconds of a clock that never goes back.
    uint64_t (*monotonic)(void *host);
    // Seconds since 1970, or a negative number if there is no wall clock.
    int64_t (*wall_clock)(void *host);
    void (*sleep)(void *host, uint32_t microseconds);
    // One of the constants above. STOP ends the script. INTERRUPT raises `KeyboardInterrupt` in it, at
    // the next jump of a loop, at the next start of a function, or in a sleep, an `input()`, or an
    // operation on a file, a socket or `random` that waits. If the outermost call of this interface ends first, the
    // interrupt has no effect.
    int32_t (*poll)(void *host);
    // Call a Rust function. It returns a status and writes `*result`, as the functions of this
    // interface do. The caller releases the cell. `*result` is NULL before the call.
    int32_t (*call)(const void *function, const void *arguments, size_t count, micropython_cell_t **result);
    // Find a name in a table. On success without a result, the name does not exist.
    int32_t (*lookup)(const void *table, const uint8_t *name, size_t length, micropython_cell_t **result);
    // Only the feature `random` calls the next function, and only `environment` the last one. They are
    // always here, because a program can turn on a feature for this crate only.
    //
    // Fill the buffer with random bytes. The buffer is zeroed before the call. The result is 0, or a
    // negative error number as for the functions for files: after `EAGAIN`, the interpreter calls
    // `poll`, then it calls the function again.
    int32_t (*random)(void *host, uint8_t *buffer, size_t length);
    // The value of a variable, and its length in `*value_length`, or NULL if there is no variable. The
    // value must be UTF-8. It must stay valid until the next call of a function of this structure:
    // the interpreter copies it immediately.
    const uint8_t *(*environment_variable)(void *host, const uint8_t *name, size_t name_length, size_t *value_length);
    // Only the feature `dynamic-modules` calls this function. It is always here, as `random`.
    //
    // A module for a name that is not loaded, at its `import`: `MICROPYTHON_MODULE_NONE` if there is
    // none. For `MICROPYTHON_MODULE_RUST`, `*data` is the table for `lookup`, and `*length` has no
    // meaning. For `MICROPYTHON_MODULE_BYTECODE`, which needs the feature `bytecode`, `*data` and
    // `*length` are the unchanged output of `mpy-cross` of the same release. MicroPython does not verify
    // it: other data can corrupt memory. Both must stay valid and unchanged until `micropython_stop`. The
    // name comes from the script: it can hold any byte, also a dot, and it is UTF-8 only if the script
    // gave UTF-8.
    int32_t (*module)(void *host, const uint8_t *name, size_t name_length, const void **data, size_t *length);
    // Only the feature `socket` calls this function. It is always here, as `random`.
    //
    // The operations that send or receive return the number of bytes, and `RECEIVE` returns 0 at the
    // end of the connection. The other operations return 0. A negative result is a negative error number. After
    // `EAGAIN`, the interpreter calls `poll`, then it calls the function again with the same request.
    // It does not repeat the call after an interrupt, a stop, a timeout or on a socket that does not
    // block. It repeats `CLOSE` until the host closed the socket, or a stop comes.
    int32_t (*socket)(void *host, micropython_socket_request_t *request);
} micropython_functions_t;

// Start the interpreter in `heap`. The heap must stay valid until `micropython_stop`. The
// status is OK, MEMORY if the heap is too small, or STACK. Only one interpreter can exist.
//
// `stack_top` is an address in the frame of a caller. The stack must have `stack_limit` bytes
// below it, and also the stack that the functions of `micropython_functions_t` need. On WebAssembly,
// the limit is at most 48 KB (`MICROPYTHON_STACK_MAXIMUM`), and the stack must be below the static
// data, as the linker of Rust puts it. The status is STACK for another stack.
int32_t micropython_start(void *heap, size_t length, void *stack_top, size_t stack_limit);
void micropython_stop(void);
// Set the functions and the stack for the calls until `micropython_leave`. The interpreter
// calls `poll` once in `poll_interval` of these events: a jump of the bytecode, the start of a
// function, an exception that a function catches, an output, a byte of input or a block of a file.
// One call of `sleep` asks for at most `sleep_interval` microseconds, and `poll` follows it. 0 is
// the same as 1.
//
// If `micropython_leave` did not run after the last call of this function, the program lost a call,
// for example with the coroutine on which it was suspended. The state of the interpreter is then not
// valid: each function with a `result` returns STACK until `micropython_start`.
// On WebAssembly, an error of the engine such as `RangeError` also interrupts a call, and JavaScript
// can catch it. The interrupted call does not give its stack back, so a new instance is better than
// a new start.
void micropython_enter(const micropython_functions_t *functions, void *host, void *stack_top, size_t stack_limit, uint32_t poll_interval, uint32_t sleep_interval);
// Remove all cells. They are not valid after this call.
void micropython_leave(void);

// Run source text in `__main__`. With `evaluate`, the text is one expression and the result is
// its value.
int32_t micropython_run_source(const uint8_t *source, size_t length, bool evaluate, micropython_cell_t **result);
// These two functions exist with the feature `interactive`. The first one gives a result if the text
// is the start of a statement that needs more lines. The second one runs one statement, and writes the
// value of each expression that is not `None`.
int32_t micropython_needs_more_lines(const uint8_t *source, size_t length, micropython_cell_t **result);
int32_t micropython_run_statement(const uint8_t *source, size_t length, micropython_cell_t **result);
// Run a file in `__main__`. This function exists with the feature `import`. With the feature
// `sys`, `sys.path[0]` becomes the directory of the file, and `sys.argv` the path and the items
// of the list or tuple `arguments`. Without this feature, `arguments` has no effect.
int32_t micropython_run_file(const uint8_t *path, size_t length, const micropython_cell_t *arguments, micropython_cell_t **result);
// On success without a result, the name does not exist.
int32_t micropython_get_global(const uint8_t *name, size_t length, micropython_cell_t **result);
int32_t micropython_set_global(const uint8_t *name, size_t length, const micropython_cell_t *value, micropython_cell_t **result);
// Make a module whose names come from `lookup`. It raises `ValueError` if the module exists.
int32_t micropython_new_module(const uint8_t *name, size_t length, const void *table, micropython_cell_t **result);

// As `lookup` of `micropython_functions_t`: it finds a name in a table, and can call this interface.
typedef int32_t (*micropython_lookup_t)(const void *table, const uint8_t *name, size_t length, micropython_cell_t **result);
// Make an object of a class. The interpreter reads each attribute of the object with `lookup` from
// `table`, and a function that `lookup` gives is a method: the object is its first argument. `table`
// and `lookup` must stay valid until `micropython_stop`. All calls must give the same `lookup`.
// `name` is the name of the class for the text of the object, at most 255 bytes of valid UTF-8.
int32_t micropython_new_instance(micropython_lookup_t lookup, const void *table, const uint8_t *name, size_t length, size_t number, micropython_cell_t **result);
// Write the number of an object that `micropython_new_instance` made with `table`. It raises
// `TypeError` for another object.
int32_t micropython_instance_number(const micropython_cell_t *object, const void *table, size_t *number, micropython_cell_t **result);

int32_t micropython_new_constant(int32_t constant, micropython_cell_t **result);
// Without the feature `big-integers`, a large value raises `OverflowError`.
int32_t micropython_new_integer(int64_t value, micropython_cell_t **result);
int32_t micropython_new_float(float value, micropython_cell_t **result);
// The data must be valid UTF-8.
int32_t micropython_new_string(const uint8_t *data, size_t length, micropython_cell_t **result);
int32_t micropython_new_bytes(const uint8_t *data, size_t length, micropython_cell_t **result);
int32_t micropython_new_collection(int32_t kind, micropython_cell_t **result);
// Make a tuple of the items of a list or a tuple.
int32_t micropython_new_tuple(const micropython_cell_t *items, micropython_cell_t **result);
int32_t micropython_new_function(const void *function, micropython_cell_t **result);
int32_t micropython_new_exception(int32_t kind, const uint8_t *message, size_t length, micropython_cell_t **result);
int32_t micropython_copy(const micropython_cell_t *cell, micropython_cell_t **result);
// Read one of the arguments that `call` received. `index` must be less than `count`.
int32_t micropython_argument(const void *arguments, size_t index, micropython_cell_t **result);
void micropython_release(micropython_cell_t *cell);

// The next four functions do not raise and do not allocate.
// The constant, or -1 for another object.
int32_t micropython_constant(const micropython_cell_t *cell);
bool micropython_is_kind(const micropython_cell_t *cell, int32_t kind);
// The data stays valid and does not change while the object is alive. The result is NULL if the
// object is not a `str`, or not a `bytes` object if `bytes` is true.
//
// The data of a `str` can be invalid UTF-8. A script can make a surrogate ("\ud800"), and a
// source file can contain any byte.
const uint8_t *micropython_string(const micropython_cell_t *cell, bool bytes, size_t *length);
// The name of the type. It is valid until `micropython_stop`, and can be invalid UTF-8.
const uint8_t *micropython_type_name(const micropython_cell_t *cell, size_t *length);

// The place of a MEMORY status: the innermost line of the script that was running. These two functions
// also do not raise and do not allocate.
//
// The name of the file, or of the function if `function` is true. It is NULL if it is not known. It is
// valid until `micropython_stop`, and can be invalid UTF-8.
const uint8_t *micropython_place_name(const micropython_cell_t *place, bool function, size_t *length);
// The number of the line, or 0 if it is not known.
size_t micropython_place_line(const micropython_cell_t *place);

// These functions write the value only on success.
// It raises `TypeError` for another type, and `OverflowError` for a value that does not fit.
int32_t micropython_get_integer(const micropython_cell_t *cell, int64_t *value, micropython_cell_t **result);
int32_t micropython_get_float(const micropython_cell_t *cell, float *value, micropython_cell_t **result);
int32_t micropython_length(const micropython_cell_t *cell, size_t *length, micropython_cell_t **result);

// `arguments` is a list or a tuple, or NULL for no arguments.
int32_t micropython_call(const micropython_cell_t *function, const micropython_cell_t *arguments, micropython_cell_t **result);
// `list` must be a list.
int32_t micropython_append(const micropython_cell_t *list, const micropython_cell_t *value, micropython_cell_t **result);
int32_t micropython_get_attribute(const micropython_cell_t *cell, const uint8_t *name, size_t length, micropython_cell_t **result);
int32_t micropython_get_item(const micropython_cell_t *cell, const micropython_cell_t *key, micropython_cell_t **result);
int32_t micropython_set_item(const micropython_cell_t *cell, const micropython_cell_t *key, const micropython_cell_t *value, micropython_cell_t **result);
int32_t micropython_iterate(const micropython_cell_t *cell, micropython_cell_t **result);
// On success without a result, the iterator is at the end.
int32_t micropython_next(const micropython_cell_t *iterator, micropython_cell_t **result);
// `write` returns false to stop the output. The function then raises `OSError`. One call of
// `write` can contain only a part of a character.
int32_t micropython_print(const micropython_cell_t *cell, int32_t kind, bool (*write)(void *context, const uint8_t *text, size_t length), void *context, micropython_cell_t **result);
// Give a text to `write` of the host, without the heap. It is false, and `write` does not run,
// during a function of the host, on another stack and after a lost call. `write` of `micropython_print` can call it.
bool micropython_write_output(const uint8_t *text, size_t length);
