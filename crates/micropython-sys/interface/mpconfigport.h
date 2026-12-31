// The configuration of MicroPython. The build script defines each MICROPYTHON_FEATURE_*
// macro as 0 or 1, from the Cargo features.

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#define MICROPY_CONFIG_ROM_LEVEL (MICROPY_CONFIG_ROM_LEVEL_MINIMUM)

// The source is compiled on the device. A script cannot load precompiled files, because MicroPython
// does not verify bytecode. For the feature `bytecode`, the build script sets
// `MICROPY_PERSISTENT_CODE_LOAD` for `persistentcode.c` only: the other files, such as
// `builtinimport.c`, then have no code for such files. The compiler, the virtual machine and the loader
// must use the same form of bytecode.
#define MICROPY_ENABLE_COMPILER (1)
#define MICROPY_EMIT_BYTECODE_USES_QSTR_TABLE (MICROPYTHON_FEATURE_BYTECODE)
#define MICROPY_ENABLE_GC (1)
#define MICROPY_ENABLE_FINALISER (0)

// Error reports: the type, the message and the line of each frame.
#define MICROPY_ENABLE_SOURCE_LINE (1)
#define MICROPY_ERROR_REPORTING (MICROPY_ERROR_REPORTING_NORMAL)

// Safety.
#define MICROPY_STACK_CHECK (1)
#define MICROPY_FULL_CHECKS (1)
#define MICROPY_BUILTIN_METHOD_CHECK_SELF_ARG (1)
#define MICROPY_ENABLE_VM_ABORT (1)

// Rust strings are UTF-8, so Python strings must be UTF-8 too.
#define MICROPY_PY_BUILTINS_STR_UNICODE (1)

// Built-ins that the minimum level does not have.
#define MICROPY_PY_BUILTINS_SET (1)
#define MICROPY_PY_BUILTINS_PROPERTY (1)
#define MICROPY_PY_BUILTINS_ENUMERATE (1)
#define MICROPY_PY_BUILTINS_FILTER (1)
#define MICROPY_PY_BUILTINS_REVERSED (1)
#define MICROPY_PY_BUILTINS_MIN_MAX (1)

// The module tables of Rust programs use `__getattr__`.
#define MICROPY_MODULE_GETATTR (1)

// Small buffers. Each nested import has a path buffer on the C stack. A path is also a name, and a name
// has at most 255 bytes.
#define MICROPY_ALLOC_PARSE_CHUNK_INIT (16)
#define MICROPY_ALLOC_PATH_MAX (sizeof(void *) == 8 ? 256 : 128)

#define MICROPY_USE_INTERNAL_ERRNO (1)

// Cargo features.
#define MICROPY_ENABLE_EXTERNAL_IMPORT (MICROPYTHON_FEATURE_IMPORT)
#define MICROPY_LONGINT_IMPL (MICROPYTHON_FEATURE_BIG_INTEGERS ? MICROPY_LONGINT_IMPL_MPZ : MICROPY_LONGINT_IMPL_NONE)
#define MICROPY_FLOAT_IMPL (MICROPYTHON_FEATURE_FLOAT ? MICROPY_FLOAT_IMPL_FLOAT : MICROPY_FLOAT_IMPL_NONE)
#define MICROPY_PY_BUILTINS_COMPLEX (0)
#define MICROPY_PY_MATH (MICROPYTHON_FEATURE_MATH)
#define MICROPY_PY_JSON (MICROPYTHON_FEATURE_JSON)
#define MICROPY_PY_IO (MICROPYTHON_FEATURE_JSON || MICROPYTHON_FEATURE_FILES)
// The stream methods of a socket that does not block give `None`.
#define MICROPY_STREAMS_NON_BLOCK (MICROPYTHON_FEATURE_SOCKET)
#define MICROPY_PY_BUILTINS_INPUT (MICROPYTHON_FEATURE_INPUT)
#define MICROPY_PY_SYS (MICROPYTHON_FEATURE_SYS)
#define MICROPY_PY_TIME (MICROPYTHON_FEATURE_TIME)
#define MICROPY_PY_RANDOM (MICROPYTHON_FEATURE_RANDOM)
#define MICROPY_PY_RANDOM_EXTRA_FUNCS (MICROPYTHON_FEATURE_RANDOM)
#define MICROPY_PY_STRUCT (MICROPYTHON_FEATURE_STRUCT)
// With these type codes, `struct.unpack('O', ...)` makes an object from any number, and `'S'` reads
// any address.
#define MICROPY_PY_STRUCT_UNSAFE_TYPECODES (0)
#define MICROPY_PY_COLLECTIONS (MICROPYTHON_FEATURE_COLLECTIONS)
#define MICROPY_PY_COLLECTIONS_DEQUE (MICROPYTHON_FEATURE_COLLECTIONS)
#define MICROPY_PY_COLLECTIONS_DEQUE_SUBSCR (MICROPYTHON_FEATURE_COLLECTIONS)
#define MICROPY_PY_COLLECTIONS_ORDEREDDICT (MICROPYTHON_FEATURE_COLLECTIONS)
#define MICROPY_PY_ARRAY (MICROPYTHON_FEATURE_ARRAY)
#define MICROPY_PY_BUILTINS_MEMORYVIEW (MICROPYTHON_FEATURE_ARRAY)
#define MICROPY_PY_ARRAY_SLICE_ASSIGN (MICROPYTHON_FEATURE_ARRAY && MICROPYTHON_FEATURE_EXTENDED_LANGUAGE)
#define MICROPY_PY_BINASCII (MICROPYTHON_FEATURE_BINASCII)
#define MICROPY_PY_BINASCII_CRC32 (MICROPYTHON_FEATURE_BINASCII)
// `binascii.hexlify` and `unhexlify`. `bytearray` and `memoryview` also get `hex`.
#define MICROPY_PY_BUILTINS_BYTES_HEX (MICROPYTHON_FEATURE_BINASCII)
// For `binascii.crc32` only: the build has no `moddeflate.c`.
#define MICROPY_PY_DEFLATE (MICROPYTHON_FEATURE_BINASCII)
// SHA-1 and MD5 need a library that the build does not have.
#define MICROPY_PY_HASHLIB (MICROPYTHON_FEATURE_HASHLIB)
#define MICROPY_PY_HASHLIB_SHA1 (0)
#define MICROPY_PY_HASHLIB_MD5 (0)
#define MICROPY_PY_HEAPQ (MICROPYTHON_FEATURE_HEAPQ)
#define MICROPY_PY_RE (MICROPYTHON_FEATURE_RE)
#define MICROPY_PY_RE_DEBUG (0)
#define MICROPY_PY_RE_MATCH_GROUPS (MICROPYTHON_FEATURE_RE)
#define MICROPY_PY_RE_MATCH_SPAN_START_END (MICROPYTHON_FEATURE_RE)
#define MICROPY_PY_RE_SUB (MICROPYTHON_FEATURE_RE)
#ifndef MICROPY_PY_BUILTINS_SLICE
// The build script sets it for `vm.c` with the feature `bytecode`. See `bytecode.c`.
#define MICROPY_PY_BUILTINS_SLICE (MICROPYTHON_FEATURE_EXTENDED_LANGUAGE)
#endif
#define MICROPY_PY_FSTRINGS (MICROPYTHON_FEATURE_EXTENDED_LANGUAGE)
#define MICROPY_PY_BUILTINS_STR_OP_MODULO (MICROPYTHON_FEATURE_EXTENDED_LANGUAGE)
#define MICROPY_PY_BUILTINS_BYTEARRAY (MICROPYTHON_FEATURE_EXTENDED_LANGUAGE)
#define MICROPY_PY_ASYNC_AWAIT (MICROPYTHON_FEATURE_EXTENDED_LANGUAGE)
#define MICROPY_PY_ASSIGN_EXPR (MICROPYTHON_FEATURE_EXTENDED_LANGUAGE)
#define MICROPY_PY_BUILTINS_STR_COUNT (MICROPYTHON_FEATURE_EXTENDED_METHODS)
#define MICROPY_PY_BUILTINS_STR_PARTITION (MICROPYTHON_FEATURE_EXTENDED_METHODS)
#define MICROPY_PY_BUILTINS_STR_SPLITLINES (MICROPYTHON_FEATURE_EXTENDED_METHODS)
#define MICROPY_PY_ALL_SPECIAL_METHODS (MICROPYTHON_FEATURE_EXTENDED_METHODS)
#define MICROPY_PY_ALL_INPLACE_SPECIAL_METHODS (MICROPYTHON_FEATURE_EXTENDED_METHODS)
#define MICROPY_PY_REVERSE_SPECIAL_METHODS (MICROPYTHON_FEATURE_EXTENDED_METHODS)
#define MICROPY_PY_DELATTR_SETATTR (MICROPYTHON_FEATURE_EXTENDED_METHODS)
#define MICROPY_PY_BUILTINS_NOTIMPLEMENTED (MICROPYTHON_FEATURE_EXTENDED_METHODS)
// For `str.encode`, `bytes.decode` and `object.__setattr__`. It also makes other behaviour
// nearer to Python: `__class__`, `__dict__`, `__name__`, `super().__init__()` and syntax errors.
// `objstringio.c` does not have it: see `closed_string.h`.
#define MICROPY_CPYTHON_COMPAT (MICROPYTHON_FEATURE_EXTENDED_METHODS)
// `time.time()` does not fit in a small integer of a 32-bit target.
#define MICROPY_PY_TIME_TIME_TIME_NS (MICROPYTHON_FEATURE_TIME && MICROPYTHON_FEATURE_BIG_INTEGERS)
#define MICROPY_PY_TIME_CUSTOM_SLEEP (1)
#define MICROPY_EPOCH_IS_1970 (1)
// UPSTREAM(#6): without `MICROPY_CPYTHON_COMPAT`, `from name import *` reads the
// loaded object as a module and does not check its type. With `sys.modules`, a script can put
// another object there. Do not set this to 1 before MicroPython checks the type. With
// `MICROPY_CPYTHON_COMPAT`, it reads `__dict__`, and `star_import.h` checks its type.
#define MICROPY_PY_SYS_MODULES (0)
// `repl.c` has the check of a statement that needs more lines. The rest of it has no user.
#define MICROPY_HELPER_REPL (MICROPYTHON_FEATURE_INTERACTIVE)

// For the tests: a collection before each allocation.
#define MICROPY_GC_ALLOC_THRESHOLD (MICROPYTHON_FEATURE_COLLECT_ALWAYS)

#if defined(__wasm__)
// The largest stack limit on WebAssembly, in bytes. The engine has its own stack for the calls, and a
// program cannot measure it. The build gives each C function at least 16 bytes of the stack in linear
// memory (`-fstack-protector-all`), so this limit also limits the other stack. A recursion filled
// the stack of a worker in Chromium 156, the smallest one, at 67 KB or more.
#define MICROPYTHON_STACK_MAXIMUM (48 * 1024)
#endif

// The stack that C functions can use between two checks of the limit.
#define MICROPY_STACK_CHECK_MARGIN (256 * sizeof(void *))

void micropython_write(const char *text, size_t length);
#define MP_PLAT_PRINT_STRN(text, length) micropython_write(text, length)

// This function removes incomplete modules, then calls the function of MicroPython.
#define mp_builtin___import__ micropython_import

// `poll` runs at each jump of the bytecode, at the start of each function, when a generator continues and
// after each exception that a function catches. A recursion can have no jump and no return: each call
// can end with an exception.
//
// The virtual machine calls the hooks with no name for the place. `KeyboardInterrupt` can come only here:
//
// - In the first hook, if the value stack of the frame is empty. This is the start of a function, or the end
//   of a `for` loop whose iterator raised `StopIteration`. The stack is not empty at the start of an `except`
//   or `finally` block, in a `finally` block, between `__aenter__` and the block that calls `__aexit__`, and
//   in a generator that continues. A generator that waits for another one must first let that one run.
//   The start of `__exit__` and of `__aexit__` does not raise: the interrupt waits for the next place.
// - At a jump that goes back: `ip` is the next instruction, and `code_state->ip` is the one that jumps. Each
//   loop has such a jump, and the compiler makes no other. A jump that goes forward can be the `if` of a
//   `finally` block, or a part of the code that calls `__aexit__`.
//
// These places can still cut a clean-up: a loop in a `finally` block, in `__exit__` or in `__aexit__`, and
// the start of a function that one of them calls.
struct _mp_obj_fun_bc_t;
void micropython_poll_start(const struct _mp_obj_fun_bc_t *function);
void micropython_poll_jump(bool back);
// After a caught exception, the first hook also clears the stack. At the start of a function, `exc_sp` is
// below `exc_stack`, because no `try` block is active.
void micropython_clear_stack(void);
#define MICROPY_VM_HOOK_INIT \
    micropython_poll_start(sp < code_state->state ? code_state->fun_bc : NULL); \
    if (exc_sp >= exc_stack) { \
        micropython_clear_stack(); \
    }
#if defined(__wasm__)
// The collector runs only at safe points. `webassembly.c` has the reason. It counts the new blocks,
// and it has a function around the virtual machine.
#undef MICROPY_GC_ALLOC_THRESHOLD
#define MICROPY_GC_ALLOC_THRESHOLD (1)
#define MICROPY_WRAP_MP_EXECUTE_BYTECODE(name) micropython_execute
void micropython_safe_point(void);
// If a mark stack is full, a collection reads the table of the complete heap again. A list with more
// objects than this fills it. There are many collections, and 16 KB is little memory here.
#define MICROPY_ALLOC_GC_STACK_SIZE (4096)
// The safe point is first: an interrupt at each jump must not prevent each collection.
#define MICROPY_VM_HOOK_LOOP micropython_safe_point(); micropython_poll_jump(ip <= code_state->ip);
#else
#define MICROPY_VM_HOOK_LOOP micropython_poll_jump(ip <= code_state->ip);
#endif

// The jump code of MicroPython for Xtensa does not support register windows. AddressSanitizer
// supports only `longjmp`.
#if defined(__has_feature)
#if __has_feature(address_sanitizer) && !defined(__SANITIZE_ADDRESS__)
#define __SANITIZE_ADDRESS__
#endif
#endif
#if defined(__XTENSA_WINDOWED_ABI__) || defined(__SANITIZE_ADDRESS__)
#define MICROPY_NLR_SETJMP (1)
#endif

typedef long mp_off_t;

// UPSTREAM(#4): when the heap is full, MicroPython puts the arguments of a bound
// method or the state of a function on the stack. It does not compare the size with the stack
// limit, so a script can write below the stack. The check raises `RuntimeError`. Use
// `__builtin_alloca` alone when MicroPython has this check.
size_t micropython_check_stack(size_t size);
#undef alloca
#define alloca(size) __builtin_alloca(micropython_check_stack(size))

#define MICROPY_HW_BOARD_NAME "embedded"
#define MICROPY_HW_MCU_NAME "unknown"
#define MICROPY_MPHALPORT_H "mphalport.h"
// There are no pins. Without this line, `mphal.h` includes a file for them.
#define mp_hal_pin_obj_t
