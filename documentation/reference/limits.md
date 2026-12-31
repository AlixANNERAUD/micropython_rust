# Limits

## Fixed limits and defaults

| Item | Value |
| --- | --- |
| Interpreters at a time | 1 |
| `Limits::stack`, default | 8 KB on a 32-bit target, 128 KB on a 64-bit target |
| Margin that the interpreter keeps inside `Limits::stack` | 1 KB on a 32-bit target, 2 KB on a 64-bit target |
| `Limits::poll_interval`, default | 256 events |
| A Python name, such as a variable, an attribute or a module in Rust | At most 255 bytes. In a script, a longer name raises `RuntimeError` |
| Name of a class of the program | At most 255 bytes. `Python::instance` gives a `RuntimeError` for a longer one |
| A module of `Host::module` (feature `dynamic-modules`) | Its name has no dot, so it has no submodules. Exception: with the feature `import`, a table with the entry `__path__` (the name of a directory) loads its submodules from the files of that directory. It stays loaded until the interpreter stops |
| A module as bytecode (feature `bytecode`) | The output of `mpy-cross` for MicroPython 1.29.0, without native code |
| Arguments of one call | At most 255 positional arguments and 255 keyword arguments. Each replacement field of an f-string is an argument |
| Targets before and after `*name` in an assignment | At most 255 on each side |
| Variables that a function takes from an outer function | At most 255 |
| A variable of a function that an inner function uses | The function then has at most 256 local variables. The variables that it takes from an outer function count too. A parameter that an inner function uses is one of the first 256 of these variables |
| Blocks that one `break` or `continue` leaves | At most 127 inside the loop. Each item of a `with` is one block, and a `try` statement is up to three |
| Jump targets of one function, class or module | At most 32,768. A statement such as `if`, `while` or `try` needs a few: a simple `if` needs two |
| Local variables of one function, with the values that it holds at one time, such as the items of a list display | At most 65,535 |
| A script over one of the seven limits above | It does not run: `SyntaxError: too complex to compile` |
| Operands of one expression, such as `a or a or a` | Less than 2^24. The interpreter does not check this. A script needs a heap of about 340 MB to reach it |
| Names in one interpreter | At most 65,535, with the built-in names. After this, code that needs a new name raises `RuntimeError: too many names`. A character of a string, such as `'é'[0]`, can also need a new name |
| Path of an imported file | At most 127 bytes on a 32-bit target, 255 bytes on a 64-bit target. A longer path raises `RuntimeError: path too long` |
| Files that `import` opens at a time | 1 |
| Files that a script opens at a time | No limit in the crate. Your `Files::open` can refuse a file |
| Name of an entry of a directory, for `os.listdir` and `os.ilistdir` | At most 256 bytes. A longer name raises `OSError` |
| Bytes that one call of `Files::read` asks for | 64 for `import`. For a script: 1 for `readline`, `readlines` and `for`, at most 256 for `read()`, the length of the buffer for `readinto`, and `n` for `read(n)`. In text mode, `read(n)` can ask for a few bytes more |
| Sockets that a script opens at a time | No limit in the crate. Your `Sockets::open` can refuse a socket |
| Bytes that one call of `Sockets::receive` asks for | 1 for `readline`, at most 256 for `read()`, the length of the buffer for `recv_into` and `readinto`, and `n` for `recv(n)` and `read(n)`. `Sockets::receive_from` asks for `n` for `recvfrom(n)` |
| Timeout of a socket, `settimeout` | Less than 1e9 seconds, for one operation of the program. It needs a `Host::monotonic` that moves |
| Longest call of `Host::sleep` | `Limits::sleep_interval`, default 10,000 microseconds. A longer sleep is many calls |
| Integers without `big-integers` | 31 bits on a 32-bit target, 63 bits on a 64-bit target, with the sign. A larger result raises `OverflowError` |
| Integers from and to Rust | The range of `i64`, also with `big-integers` |
| Floating-point numbers | Single precision |
| Numbers that `random.randrange` and `random.randint` get, and the length for `random.choice` | From -2147483647 to 2147483647. A larger one raises `OverflowError` |
| Bits of `random.getrandbits` | At most 32 |
| Time of `asyncio.sleep` and `asyncio.wait_for` | Less than 2^29 milliseconds (about 6 days) on a 32-bit target. A longer time raises `OverflowError` |
| Tasks of `asyncio` | No limit in the crate. Each wait looks at the waiting tasks, so use tens of tasks, not thousands |
| Time between two attempts of a stream of `asyncio` whose socket is not ready | 1 ms, then twice as long each time, at most 16 ms. A task thus sees new data up to 16 ms late, and each task that waits for a socket wakes the program about 60 times in a second |
| Size of a format of `struct` | At most the size of the heap. A larger one raises `ValueError` |
| Items of an `array`, a `memoryview` or a `bytearray` with slices, with the feature `array` on a 32-bit target | At most 16,777,215. A slice of a longer one raises `OverflowError` |
| Maximum length of a `deque` | At most the size of the heap divided by the size of a pointer. A larger one raises `MemoryError`, or `OverflowError` if it does not fit in a machine word |

A stack limit that is not much larger than the margin gives `SetupError::StackTooSmall`, `Error::Stack` or
`RuntimeError`. The text of the exception can then be `<unprintable object>`.

## WebAssembly

These limits apply to `wasm32-unknown-unknown`, also with the values above.

| Item | Value |
| --- | --- |
| Largest `Limits::stack` that has an effect | 48 KB. A larger value counts as 48 KB |
| Calls of a Python function inside itself, with 48 KB | About 230 |
| Depth at which an assignment, `if`, `del`, `with` or `import` still compiles | About 110 calls. Deeper, the script gets a `RuntimeError` |
| Part of the heap for the garbage collector | 1/8 |

The garbage collector of this target has these effects:

- A function in C that allocates much memory can raise `MemoryError` although garbage exists.
- Garbage that is older than a running call stays until this call ends.
- A function in C that calls Python often, such as `sorted` with a key function, is slow when many objects are live.

If the engine has less stack than usual, it can raise a `RangeError` in the middle of an operation. JavaScript can catch
it. Each later operation then returns `Error::Stack`, and the program needs a new instance of the module.
[The design](../../DESIGN.md) explains these limits.

## Depth of calls

Each nested call uses stack. These depths are for the function `def f(n): return 0 if n == 0 else 1 + f(n - 1)`, with no
feature. The C compiler was GCC 14.2, and the Rust compiler was 1.100.

| Target | Build | `Limits::stack` | Nested calls |
| --- | --- | --- | --- |
| `thumbv7em-none-eabihf`, emulated Cortex-M4F | release, `opt-level = "s"`, link-time optimisation of Rust | 4 KB | 10 |
| the same | the same | 8 KB, the default | 28 |
| the same | the same | 16 KB | 65 |
| `aarch64-unknown-linux-gnu` | release | 128 KB, the default | 285 |
| `aarch64-unknown-linux-gnu` | debug, as `cargo run` | 128 KB, the default | 82 |

A debug build uses much more stack than a release build. Another function, compiler or feature gives another depth:
measure with your scripts. See [how to choose the stack](../how-to/choose-heap-and-stack.md).

## What the limits do not cover

- **Long operations in C.** `poll` runs between the steps of the Python code, not inside one operation in C. Examples
  are `sum(range(10000000))`, a sort of a large list, a `replace` on a long string, or a calculation with very large
  integers. MicroPython sorts with a quicksort: a list that is already sorted is its slowest case. A search of the module
  `re` calls `poll`.
- **The real stack.** The crate does not compare `Limits::stack` with the stack of the program.
- **Memory after an error.** The garbage collector reads the stack and cannot tell an old word from an address. An
  object that nothing uses can thus stay in memory until the word changes. After a script catches `MemoryError`, it can
  use the memory of the failed calls again. This is not certain in five cases: it then calls functions more deeply than
  before the error, a generator catches the error, `exec`, `eval` or `import` runs the text, Rust starts the Python code
  with another operation than `execute`, `evaluate`, `run_file` or `call`, or the C code has no optimisation. A new
  interpreter starts with an empty heap.
- **Received data in a full heap.** `recv` and `recvfrom` of a socket can raise `MemoryError` after the program gave the
  data. This data is lost. `recv_into` and `readinto` do not have this limit.
- **A full heap in `asyncio`.** If the heap is full when the loop of `asyncio.run` starts or stops a task, `run` raises
  `MemoryError`, and all tasks stop. Limit the number of connections that your `Sockets::accept` gives.
- **The place of a `MemoryError`.** `Error::Memory` has the innermost line only, not the complete traceback. The place is
  not known if no script was running. Three more limits apply when a script keeps an exception object and raises it again:
  - The place is that of the first raise, until the program gets the error or the script sets `__traceback__` to `None`.
  - If the heap has no space for a traceback, the interpreter keeps the place of one `MemoryError` only. If a second one
    needs it, the first exception loses its place. It then gets no other place, also when memory is free again, until the
    program gets the error or the script sets `__traceback__` to `None`.
  - When the program gets a `MemoryError`, the exception object loses its traceback, also if the script still handles it.
    `sys.print_exception` then prints no traceback. A later `raise` without an object gives the line of the caller, or
    no place at the level of the module.

  To set `__traceback__` has no effect for an instance of a subclass of `MemoryError`.
- **Time.** There is no time limit. Use [`Host::poll`](../how-to/stop-a-script.md).
- **Interrupts.** `Control::Interrupt` has an effect only at the next turn of a loop, at the next start of a function, or
  in a sleep, an `input()`, `os.listdir`, `os.ilistdir`, a search of `re`, or an operation on a file, a socket or
  `random` that waits. An interrupt before the end of the operation of Rust, with none of these places after it, has no effect. In `sum(g())`, where `g` contains
  `yield from range(1000)`, it waits for the end of `sum`.
- **Clean-up after an interrupt.** An interrupt can also come in a `finally` block, in `__exit__` or in `__aexit__`. A
  loop, a sleep, an `input()`, a file, a socket or `random` that waits, `os.listdir`, a search of `re`, or a call of a
  Python function in this clean-up can then skip the rest of it. The start of a function with the name `__exit__` or `__aexit__` does not raise the exception. The
  wrapper of a decorator, a `lambda` and `__exit__ = release` have another name, so their start raises it.
- **Generators after an exception.** After an interrupt or another exception in the body of `for x in g():`, the generator
  stays suspended. Its `finally` and `with` blocks never run, because MicroPython does not close it.
- **Exceptions in a class or a dictionary.** After an exception in the body of a `class` statement, the names that the
  module defines go into the unfinished class, and a function does not find them. This stays until the end of the
  operation of Rust. If `__hash__` raises an exception while a dictionary or a set grows, the container loses entries. An
  interrupt can cause both.

## Restrictions of the build

- The build needs no C library. On a target with no operating system, the C code uses no header of a C library.
- Windows is not supported: the build stops with an error. UEFI on x86_64 is refused for the same reason.
- `-flto` in `CFLAGS` is not supported: the code after a Python exception can then be wrong
  ([issue 9](https://github.com/AlixANNERAUD/micropython_rust/issues/9)).
- With Clang, a floating-point value of the C code can be wrong after a Python exception
  ([issue 8](https://github.com/AlixANNERAUD/micropython_rust/issues/8)). This applies to a target that has
  floating-point registers. The values of Rust do not change.
- On a target without atomic exchange, such as `thumbv6m-none-eabi`, call `Interpreter::new` from one task only. Calls
  at the same time can leave the interpreter marked as active.

## Names that the C archives define

The functions of the interface start with `micropython_`. Those of the math library (feature `float`) also start with
`micropython_`. MicroPython defines more global names, and many have no common prefix, for example `utf8_get_char`,
`unichar_isalpha`, `ringbuf_put16`, `scope_new` and `str_format_obj`. A program that links other C code with the same
names gets a link error.
