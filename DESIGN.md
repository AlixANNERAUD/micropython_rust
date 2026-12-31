# Design

Two crates embed MicroPython v1.29.0. `micropython-sys` contains the C sources, the build script and a small C interface. `micropython` contains the safe API. Neither crate uses an operating system, an async runtime, a hardware crate or an allocator. The program supplies everything through the `Host` trait and the arguments of `Interpreter::new`.

## Build

`crates/micropython-sys/micropython/` is a Git submodule: the official MicroPython repository at one release tag, unchanged. After a clone, `git submodule update --init` fetches it. The nested submodules of MicroPython are not necessary. The version metadata of `micropython-sys` names the release.

MicroPython needs four generated headers. They depend on the configuration, and the Cargo features change the configuration. The build script generates them for each build, in Rust. It runs the preprocessor of the C compiler on each source file, and collects the names (`build/tables.rs`). There are two reasons for this choice:

- A table has only the entries that the selected features use. Committed files for a fixed set of configurations would need one file for each combination of features, or unused entries that take flash.
- No generated file is in the repository, so no file can be out of date.

Continuous integration compares the output with the Python scripts of MicroPython.

On a target without an operating system, the crate supplies the C headers (`interface/freestanding/`). These headers declare only the functions that the crate documents, so a new dependency on the C library is a compilation error.

## How handles stay alive

The garbage collector scans the C stack, the registers and the root pointers. It does not scan the Rust heap or Rust statics. Rust can move a handle to a `Box`, so a scan of the stack is not sufficient.

Each `Object` therefore points to a cell. A cell is one block of the MicroPython heap (16 bytes on a 32-bit target). It holds the object and is in a doubly linked list that starts at a root pointer. The collector finds each live handle, wherever Rust stores it. `Drop` unlinks and frees the cell. `core::mem::forget` keeps the cell until the end of `run`.

The lifetime `'python` of each handle is invariant and new for each call of `Interpreter::run`. A handle cannot leave the closure, so a program cannot use it after the interpreter stops.

The address of a local variable of `run` is `stack_top`. The C frames are always below it. The scan does not need to include Rust frames.

## How exceptions cross each border

MicroPython raises an exception with a non-local jump. A jump must not cross a Rust frame.

- **Rust calls C.** Each C function that can raise uses `protect`. This function sets an `nlr_push` point and an abort point, calls the operation, and returns a status. It restores the globals, the locals and the heap lock, because an abort skips the code that does this.
- **C calls Rust.** Each Rust function returns a status. The C function that called it raises the exception after the return.
- **Abort.** `poll` can stop the script. It runs at each jump of the bytecode, at the start of each function and after each exception that a function catches. The start of a function is necessary: a recursion in which each call ends with an exception has no jump. The jump of the abort goes to the abort point of the innermost `protect`, not of the outermost one. If a Rust function is between two `protect` calls, it receives `Error::Abort`. When it returns, C continues the abort, whatever the Rust function returned.
- **Interrupt.** `poll` can also ask for a `KeyboardInterrupt`. The interface only records this, because `print`, the parser and an import call `poll` while they hold a state. The exception comes at the next jump of the bytecode that goes back, at the next start of a function, or in a function in C that waits for the host: a sleep, `input()`, an operation on a file, a socket or `random`. Each endless loop has a jump that goes back, and each recursion has the start of a function. The other places of `poll` could skip a clean-up: a jump that goes forward can be in a `finally` block, and after a caught exception the virtual machine can be at the start of this block. The start of `__exit__` and `__aexit__` also does not raise it: the interrupt waits for the next place, so a `with` block releases its object. `close` of a file raises it only after the host closed the file. The virtual machine raises and catches the exception itself. Its direct callers then restore the globals and the state of a generator, as for each other exception. A function in C that called the script gets the exception too, and two of these functions do not restore their state ([limits](documentation/reference/limits.md)). The exception object is static, so a full heap does not prevent it. The end of the outermost `protect` removes an interrupt that nothing raised. An abort wins over an interrupt.
- **Panic.** The Rust functions that C calls are `extern "C"`. A panic that reaches them stops the process. It does not unwind into C.

**The place of a `MemoryError`.** A full heap has no space for a traceback. The state of the C interface thus has the place of one error: the names of the file and of the function, and the line. This takes 16 bytes on a 32-bit target. The traceback of the exception refers to this place. The state also has the address of the exception. Thus an exception never shows the place of another one. It loses its place when another exception needs the state. The static buffer of MicroPython for this purpose is not in use: it takes 24 bytes, and it gives the first exception the place of the second one. `protect` moves the place to the cell of the result, and removes the traceback of the exception. A later error can thus use the state, and a script can raise the same object at another line. In Rust, `Error::Memory` owns this cell, so an error keeps its place until the program drops it. An error that Rust makes has no cell, and reads nothing from the interpreter.

`nlrxtensa.c` is for the CALL0 convention only. The ESP32 family uses register windows, and there MicroPython falls back to `setjmp`. The crate supplies these two functions in assembly, so that no C library is necessary.

MicroPython saves only `d8`-`d10` on Cortex-M with floating-point registers, and no floating-point register on RISC-V and AArch64. The Rust compiler can use the others. Two rules make this correct. With GCC, the C code does not use the registers that MicroPython does not save. Also, `protect` saves all of them.

## Reentrancy

`Host` functions receive no `Python` token, and `run` borrows the interpreter mutably. A `Host` implementation can still find a token, for example in a scoped thread-local variable. The C code is then in the middle of an operation, and a nested call could free or change the memory that it uses. A flag in the C interface (`running`) is therefore true while MicroPython runs. It is false only during a call of a Rust function of a module. While it is true, each call that could run Python or allocate returns `Error::Stack`. This includes `Display` of an `Object`: its formatter belongs to the program and can own a handle.

A program writes its own text to `Host::write` with the token (`core::fmt::Write` for `Python`), because `run` borrows the host. This call uses the same flag and the same check of the stack, so a function of the host never runs inside another one. A formatter can make this call: no function of the host runs then, and `Host::write` cannot change an object.

A second `Interpreter::new` returns an error. On a target without atomic exchange (Cortex-M0), an algorithm with loads and stores only sets the mark "active". On such a target, a call of `Interpreter::new` can overlap another call or the drop of an interpreter. The mark can then stay set, and each later call fails. Two interpreters never exist.

A Rust function that Python calls receives a `Python` token and can call Python again. The table of functions gives shared references (`Fn`), so a nested call does not create two mutable references.

No lock and no critical section is held during a call to `Host`. Each `Host` function can suspend the program.

## Modules in Rust

A `Module` is a constant table of names and values. It stays in flash. The interpreter allocates one module object with a `__getattr__` function that searches the table. It creates a function object when a script reads the name. With 140 functions, a small script that calls one of them needs a heap of 1.6 KB on Cortex-M4. If it stores all 140 functions in an object first, it needs 22.6 KB (`emulation/src/bin/table.rs`). Rust does not know the layout of a MicroPython structure. There is no registration of single functions at run time, because no test showed a need for it.

**Modules at an import.** With the feature `dynamic-modules`, `Host::module` gives a table for a name that is not loaded. MicroPython has no function for this. The build script therefore renames two calls of `py/builtinimport.c`. The call that looks for a built-in module goes to `micropython_find_module`: it asks the program after the built-in modules and before the files. A module is complete before the loaded modules have its name, so a full heap leaves no part of it. With an empty `sys.path`, MicroPython does not look in the loaded modules, so this function returns a loaded module that has a table. The call that reads `__path__` for a dotted name goes to `micropython_load_path`, because a table raises `AttributeError` for this name and the script must get `ImportError`. This is a feature, and not only a default function, because the linker cannot know that `Host::module` always gives `None`: a program that does not use it would still contain the code for a module with a table.

**Bytecode.** With the feature `bytecode`, `Host::module` can also give the output of `mpy-cross`. MicroPython does not verify bytecode, so only the program can give it, with an `unsafe` promise. The build script turns on the loader for `py/persistentcode.c` and `py/qstr.c` only. The other files stay without it, so `import` and `exec` have no code that loads bytecode. The code, the names and the strings stay in the data of the program. The interface adds four parts to the loader:

- The loader calls itself for each nested function and tuple. Two of its calls thus go to functions that check the stack first.
- An exception or a stop in the body removes the name of the module and restores the variables of the script.
- With an empty `sys.path`, a second `import` must find the module. Only the loader of bytecode writes a table of names in the module object. This table is the mark, because a script cannot reach it.
- The virtual machine takes an opcode that it does not have as a small integer, and its stack is then wrong. `mpy-cross` makes one opcode that depends on a feature, for a slice. The virtual machine thus always has it with `bytecode`, and it raises `NotImplementedError` without `extended-language`.

On WebAssembly, the loader holds objects that the collector cannot see. This is correct, because it has no safe point: see the end of the conditions in `interface/webassembly.c`. `tools/update-micropython.sh --check` fails if the loader changes. All code uses the form of bytecode with a table of names for each module. A script in text then needs a little more heap (384 bytes in the program `measure`).

**`asyncio`.** The feature `asyncio` adds one Python file of the crate (`crates/micropython/python/asyncio.py`), from the files of MicroPython, as bytecode in flash. The crate gives it before `Host::module`, so a program cannot replace it by mistake. It does not use `extmod/modasyncio.c`: this file does not check the types of its arguments, so a script could write in other objects. In Python, each access is checked, also after a script changes a part of the module. The queue of the loop is a list in the order of the times: it needs less code than the pairing heap of MicroPython, and each insertion looks at the waiting tasks. A stop does not run the `finally` block of `run`, and Python cannot see that a loop ended without it. The C interface thus counts the outermost operations of Rust, and the built-in module `_asyncio` gives this number.

**Streams of `asyncio`.** With the features `asyncio` and `socket`, a second file (`python/asyncio_streams.py`) has the streams. `asyncio.__getattr__` imports it at the first use, so a script without streams takes no heap for them. `_asyncio.streams` tells `asyncio.py` if the module `socket` exists. MicroPython waits for a socket with `select`, which each network stack of a program would have to supply. The streams instead try the operation without blocking, and sleep 1 to 16 ms between two attempts. This needs no new function of the program, and cancel and stop work as for each sleep. A later version can add a function of `Sockets` with a default that waits for several sockets, and use it in place of the sleep. A stream keeps the received data in its object, not in a local variable, so a cancel loses no data.

## A Python prompt

The feature `interactive` gives the two parts of a prompt that need MicroPython: the check for more lines, from `py/repl.c`, and a statement whose values go to the output (`MP_PARSE_SINGLE_INPUT`). The program has the loop, because only the program knows its terminal. The loop of MicroPython blocks, and it keeps the state of one terminal in global variables.

The check needs a zero byte at the end of the text, so the interface copies the text to the heap. In this copy, it replaces each zero byte of the text. The check would stop at such a byte, and after three quotes it would ask for more lines without end.

## Sockets

The module `socket` is `interface/socket.c`, not `extmod/modsocket.c`. That file needs the list of network interfaces of MicroPython and finalisers, and it calls the network through a table that a script can reach. Our module follows the rules of the files: it waits with `poll`, and a socket has the number of its `run`.

`socket.socket` is a function, and the type of its result has no constructor. A script thus cannot make a subclass, which could call a method before the socket exists. All operations use one function of the program with a request, so the interpreter has one loop that waits. The host of an address is the text of the script: the program resolves it, so the crate has no name resolution and no parser of addresses. The address of the other side goes the opposite way as text. `accept` allocates its complete result before the call of the program, so a full heap loses no connection. The C code writes the text of this address with the formatting of MicroPython, because the formatting of Rust costs about 2.7 KB more flash.

## Objects of the program

A `Class` is a constant table, as a `Module`. An object is one C type in `interface.c`. It holds the address of its class, a number and the name of the class, in one block of the heap. It does not hold a Rust value: such a value needs a finaliser. The collector for WebAssembly does not support finalisers, and a finaliser runs at an unknown time.

The address of the class is its identity, so a class is a `static`. Each thread can read a `static`. The functions of a class are thus `Sync`, and a class has its own type of value, `Member`: a `Value` can hold a function that is not `Sync`.

The function that finds a name in a class is not in `micropython_functions_t`: `micropython_new_instance` receives it. A program that makes no object thus contains neither this function nor the C type.

A function in C, such as `sum`, calls `__next__` with no jump of the bytecode. The lookup of `__next__` thus calls `poll`, and it raises an interrupt. Without this, the program cannot stop such a function if `__next__` has no end.

## WebAssembly

The target is `wasm32-unknown-unknown`, with Clang 19 or later and no C library. Two properties of WebAssembly need another design than the other targets.

**The collector.** WebAssembly keeps the local variables of a function outside linear memory. The collector cannot see an object that only a suspended C function holds. For example, `sorted` holds its new list while it calls the key function. The collector thus runs only at safe points. These are a jump of the bytecode, the start of a call from Rust, and the end of a call. The last point applies only to a call of the virtual machine or of a Rust function. Each block of the heap has a stamp with its age. A collection frees only blocks that are younger than the innermost of these calls, because a suspended C function can hold only older ones. The stamps use 1/8 of the heap. `interface/webassembly.c` has the full argument and the conditions that it needs from MicroPython.

The collector still reads the frames of the suspended functions in linear memory, because they contain arrays of objects. These frames also have words that no function writes, and an old address in such a word keeps garbage alive. The collector thus reads no frame of the innermost call, and no frame of the program that called the interpreter. `run` clears the part of the stack that is not in use. Before a script or a function runs, the interface clears the place of the next frames, and the measures of "Memory after an error" also apply.

Four consequences are visible. A C function that allocates much memory without a safe point can get a `MemoryError` although garbage exists. Garbage that is older than a running call stays until this call ends. The end of a call that filled the heap does not always collect. A script that catches the `MemoryError` can need a jump of the bytecode before the memory is free. A loop has such a jump. A C function that calls Python often can cause one collection for each call, and its time increases with the number of live objects: `sorted` of 200 items with a key function takes 2 to 4 seconds when 3000 other objects are live.

**The stacks.** A program has a stack in linear memory and the stack of the engine, which it cannot measure. Each C function uses at least 16 bytes of linear memory (`-fstack-protector-all`), so that one limit covers both. The interface reduces a larger limit to 48 KB. Some functions of the MicroPython compiler use much more of the stack of the engine, so their check counts the used stack twice. This gives two limits. A Python function can call itself about 230 times, and `eval` of an expression works almost to this depth. An assignment, `if`, `del` or `with` compiles only in the first half: `exec('a = 1')` and an `import` raise a `RuntimeError` at a depth of more than about 110 calls. If the engine has less stack than usual when JavaScript calls the program, it can still raise a `RangeError` in the middle of an operation. JavaScript can catch this error. Each later operation then returns `Error::Stack`, and the program needs a new instance.

Non-local jumps are WebAssembly exceptions in the older ("legacy") format. The new format needs Chrome 137, Firefox 131 or Safari 18.4. Browsers can remove the older format in the future; the change is then one option in `build.rs`. The tests run in Node, Chrome and Firefox, not in Safari.

## Risks

- **Conservative scan.** A C compiler can keep only an interior pointer to an object. The collector then frees a live object. MicroPython has this risk on all its ports. The C interface keeps the address of the block until the end of the call (`micropython_keep_alive`). `mise run test-stress` collects at each allocation, also in a release build.
- **Register collection.** The code is different on each architecture. The tests force a collection at each allocation, and run on the emulated targets. [The targets page](documentation/reference/targets.md) gives the status of each target.
- **Stack limit.** MicroPython checks the stack only at some calls. `interface/recursion.h` and `micropython_check_stack` add the checks that are missing for recursion in C and for large arrays on the stack. The margin between two checks is a constant, not a proof.
- **Faults of MicroPython.** A short script can crash MicroPython, for example with `return` in the body of a class. `interface/recursion.h` and `interface/recursion.c` also contain the corrections of these faults. The build script includes the header before the files of `CHECKED_SOURCES`, so the submodule stays unchanged. Some macros of the header depend on the text of these files. A test for each correction fails if a new release changes this text. `interface/random.c` includes `extmod/modrandom.c` and corrects in the same way a range that the generator never ends. `interface/deque.c` includes `py/objdeque.c` and replaces its iterator. `interface/heapq.c` includes `extmod/modheapq.c` and checks the length of the list after each comparison. `interface/re.c` includes `extmod/modre.c`: it calls `poll` during a search, and corrects the memory faults of `re.compile` and `re.sub`. The build script includes `interface/array_checks.h` before `py/objarray.c`: an array that grows does not free its old items, so a `memoryview` and a buffer of C stay valid. `interface/arguments.c` replaces the function that makes a call with `*` or `**`.
- **Memory after an error.** An old word on the stack can look like a pointer. It keeps an object alive that nothing uses, and all objects that this object refers to. This is safe, but the memory can stay in use until the word changes. Four measures prevent this for a script that catches `MemoryError`:
  - The collector reads neither the frame of the outermost `protect` nor a frame above it. The program can have an old word there for as long as its function runs. These frames hold no object that is not a root.
  - The interface compiles a script in a function that returns before the script runs. The interface then clears the place of the next frames, and `protect` does the same before a script or a call of a Python function. This is 512 bytes, less than the margin of the stack limit. The other operations of Rust do not pay this cost.
  - The collector records the lowest address that it reads. After a caught exception, the virtual machine clears the stack from its own frame to this address. The end of `protect` does the same.
  - On Xtensa, this also clears the registers of the windows that no function uses. A function can spill a register that it did not write.

  The script, or a Python function that Rust calls, can then use the memory of the objects that only the failed calls held. Four cases have no such guarantee. After the error, a call can go deeper in the stack than the collector did before, and find an old word there. A function that waits, for example the caller of a generator that catches the error, can have an old word in its frame. Text that `exec`, `eval` or `import` runs can keep the memory until this text ends. Python code that another operation of Rust starts, for example `__str__`, can start with old words below it. The guarantee is only for optimised C code.
- **Counts of the compiler.** The compiler does not check that a count fits in its field of the bytecode or of a structure. `interface/recursion.c` checks the counts that the bytecode keeps. The build script includes `interface/wide_counts.h` before the files that share the structures of the compiler: two of their 16-bit counts can wrap.
- **Another stack.** A program can call Python from a coroutine that it started inside `run`. The scan would then read unrelated memory. `protect` returns `Error::Stack` if the stack pointer is not in the range that `run` set. A coroutine stack can also be an array in this range. `protect` refuses it if it is above a C frame that waits, because the collector would not read this frame. A Rust function, a function of `Host` or a formatter can also suspend such a coroutine. The suspended calls of the interpreter must then end in the reverse order of their start. If not, a script would use the jump point of another stack. When a function of a module or a formatter returns, the interface compares the jump point and the mark `running` with those that it left, and a difference stops the process with a trap.
- **Collector for WebAssembly.** Its argument depends on the text of five files of MicroPython. `mise run check-micropython` fails if one of them changes. `mise run test-access` checks each access to the heap, in the tests and in the scripts of MicroPython. It cannot see an access to a block that is already in use again.
- **Lost interpreter.** A program can free a coroutine stack without `Drop`. The mark "active" stays set. `Interpreter::recover` clears it. This function is `unsafe`, because Rust cannot check that no code of the lost interpreter can run again. If the program still owns the interpreter, the next `run` finds that the last one did not end. The state can then be incomplete, so each operation returns `Error::Stack` until the program drops the interpreter and starts a new one.
- **Number of names.** MicroPython keeps the number of some names in 16 bits, and does not check it. After 65,535 names, a function would get the name of another one. The two functions that add a name are thus in `interface/port.c`. They refuse a new name before MicroPython adds it, and raise `RuntimeError`. No other code needs a check. The feature `collect-always` has a limit of 5,000 names, because a test with 65,535 names is slow.
- **Hostile scripts.** A fault in the C code can corrupt memory. This API does not prevent it.
