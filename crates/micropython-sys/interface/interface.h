// The C interface that Rust uses. No type of MicroPython appears here.
#pragma once

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

// A reference to a Python object that the garbage collector can find.
typedef struct _micropython_cell_t micropython_cell_t;

// The result of each function that can raise. For EXCEPTION and EXIT, the cell holds the
// exception. For the other failures, there is no cell.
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
enum { MICROPYTHON_PRINT_STRING, MICROPYTHON_PRINT_REPRESENTATION, MICROPYTHON_PRINT_EXCEPTION, MICROPYTHON_PRINT_TRACEBACK };
enum { MICROPYTHON_PATH_MISSING, MICROPYTHON_PATH_DIRECTORY, MICROPYTHON_PATH_FILE };

// The functions that the Rust program supplies. None of them raises or unwinds.
typedef struct {
    void (*write)(void *host, const uint8_t *text, size_t length);
    // The next byte of the input, or -1 at the end.
    int32_t (*read_input)(void *host);
    int32_t (*path_kind)(void *host, const uint8_t *path, size_t length);
    // These two return a negative error number on failure.
    int32_t (*open)(void *host, const uint8_t *path, size_t length);
    int32_t (*read)(void *host, uint8_t *buffer, size_t length);
    void (*close)(void *host);
    // Microseconds of a clock that never goes back.
    uint64_t (*monotonic)(void *host);
    // Seconds since 1970, or -1 if there is no wall clock.
    int64_t (*wall_clock)(void *host);
    void (*sleep)(void *host, uint32_t microseconds);
    // True to stop the script.
    bool (*poll)(void *host);
    // Call a Rust function.
    int32_t (*call)(const void *function, const void *arguments, size_t count, micropython_cell_t **result);
    // Find a name in a table. On success without a result, the name does not exist.
    int32_t (*lookup)(const void *table, const uint8_t *name, size_t length, micropython_cell_t **result);
} micropython_functions_t;

int32_t micropython_start(void *heap, size_t length, void *stack_top, size_t stack_limit);
void micropython_stop(void);
void micropython_enter(const micropython_functions_t *functions, void *host, void *stack_top, size_t stack_limit, uint32_t poll_interval);
void micropython_leave(void);

int32_t micropython_run_source(const uint8_t *source, size_t length, bool evaluate, micropython_cell_t **result);
int32_t micropython_run_file(const uint8_t *path, size_t length, const micropython_cell_t *arguments);
int32_t micropython_get_global(const uint8_t *name, size_t length, micropython_cell_t **result);
int32_t micropython_set_global(const uint8_t *name, size_t length, const micropython_cell_t *value);
int32_t micropython_new_module(const uint8_t *name, size_t length, const void *table);

int32_t micropython_new_constant(int32_t constant, micropython_cell_t **result);
int32_t micropython_new_integer(int64_t value, micropython_cell_t **result);
int32_t micropython_new_float(float value, micropython_cell_t **result);
int32_t micropython_new_string(const uint8_t *data, size_t length, micropython_cell_t **result);
int32_t micropython_new_bytes(const uint8_t *data, size_t length, micropython_cell_t **result);
int32_t micropython_new_collection(int32_t kind, micropython_cell_t **result);
int32_t micropython_new_tuple(const micropython_cell_t *list, micropython_cell_t **result);
int32_t micropython_new_function(const void *function, micropython_cell_t **result);
int32_t micropython_new_exception(int32_t kind, const uint8_t *message, size_t length, micropython_cell_t **result);
int32_t micropython_copy(const micropython_cell_t *cell, micropython_cell_t **result);
int32_t micropython_argument(const void *arguments, size_t index, micropython_cell_t **result);
void micropython_release(micropython_cell_t *cell);

// The constant, or -1 for another object.
int32_t micropython_constant(const micropython_cell_t *cell);
bool micropython_is_kind(const micropython_cell_t *exception, int32_t kind);
const char *micropython_type_name(const micropython_cell_t *cell);
// NULL if the object does not have the type.
const uint8_t *micropython_string(const micropython_cell_t *cell, bool bytes, size_t *length);
int32_t micropython_get_integer(const micropython_cell_t *cell, int64_t *value);
int32_t micropython_get_float(const micropython_cell_t *cell, float *value);
int32_t micropython_length(const micropython_cell_t *cell, size_t *length);

int32_t micropython_call(const micropython_cell_t *function, const micropython_cell_t *arguments, micropython_cell_t **result);
int32_t micropython_append(const micropython_cell_t *list, const micropython_cell_t *value);
int32_t micropython_get_attribute(const micropython_cell_t *cell, const uint8_t *name, size_t length, micropython_cell_t **result);
int32_t micropython_get_item(const micropython_cell_t *cell, const micropython_cell_t *key, micropython_cell_t **result);
int32_t micropython_set_item(const micropython_cell_t *cell, const micropython_cell_t *key, const micropython_cell_t *value);
int32_t micropython_iterate(const micropython_cell_t *cell, micropython_cell_t **result);
// On success without a result, the iterator is at the end.
int32_t micropython_next(const micropython_cell_t *iterator, micropython_cell_t **result);
// `write` returns false to stop the output.
int32_t micropython_print(const micropython_cell_t *cell, int32_t kind, bool (*write)(void *context, const uint8_t *text, size_t length), void *context);
