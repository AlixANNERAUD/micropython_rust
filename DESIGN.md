# Design

Two crates embed MicroPython v1.29.0. `micropython-sys` contains the C sources, the build script and a small C interface. `micropython` contains the safe API. Neither crate uses an operating system, an async runtime, a hardware crate or an allocator. The program supplies everything through the `Host` trait and the arguments of `Interpreter::new`.

## Build

`crates/micropython-sys/micropython/` is a Git submodule: the official MicroPython repository at one release tag, unchanged. After a clone, `git submodule update --init` fetches it. The nested submodules of MicroPython are not necessary. The version metadata of `micropython-sys` names the release.

MicroPython needs four generated headers. They depend on the configuration, and the Cargo features change the configuration. The build script generates them for each build, in Rust: it runs the preprocessor of the C compiler on each source file and collects the names (`build/tables.rs`). There are two reasons for this choice:

- A table has only the entries that the selected features use. Committed files for a fixed set of configurations would need one file for each combination of features, or unused entries that take flash.
- No generated file is in the repository, so no file can be out of date.

Continuous integration compares the output with the Python scripts of MicroPython.

On a target without an operating system, the crate supplies the C headers (`interface/freestanding/`). These headers declare only the functions that the crate documents, so a new dependency on the C library is a compilation error.

## How handles stay alive

The garbage collector scans the C stack, the registers and the root pointers. It does not scan the Rust heap or Rust statics. Rust can move a handle to a `Box`, so a scan of the stack is not sufficient.

Each `Object` therefore points to a cell. A cell is one block of the MicroPython heap (16 bytes on a 32-bit target). It holds the object and is in a doubly linked list that starts at a root pointer. The collector finds each live handle, wherever Rust stores it. `Drop` unlinks and frees the cell. `core::mem::forget` keeps the cell until the end of `run`.

The lifetime `'python` of each handle is invariant and new for each call of `Interpreter::run`. A handle cannot leave the closure, and it cannot be used after the interpreter stops.

The address of a local variable of `run` is `stack_top`. The C frames are always below it. The scan does not need to include Rust frames.

## How exceptions cross each border

MicroPython raises an exception with a non-local jump. A jump must not cross a Rust frame.

- **Rust calls C.** Each C function that can raise uses `protect`. This function sets an `nlr_push` point and an abort point, calls the operation, and returns a status. It restores the globals, the locals and the heap lock, because an abort skips the code that does this.
- **C calls Rust.** Each Rust function returns a status. The C function that called it raises the exception after the return.
- **Abort.** `poll` can stop the script. The jump goes to the abort point of the innermost `protect`, not of the outermost one. If a Rust function is between two `protect` calls, it receives `Error::Abort`. When it returns, C continues the abort, whatever the Rust function returned.
- **Panic.** The Rust functions that C calls are `extern "C"`. A panic that reaches them stops the process. It does not unwind into C.

`nlrxtensa.c` is for the CALL0 convention only. The ESP32 family uses register windows, and there MicroPython falls back to `setjmp`. The crate supplies these two functions in assembly, so that no C library is necessary.

MicroPython saves only `d8`-`d10` on Cortex-M with floating-point registers, and no floating-point register on RISC-V and AArch64. The Rust compiler can use the others. Two rules make this correct: with GCC, the C code does not use the registers that MicroPython does not save, and `protect` saves all of them.

## Reentrancy

`Host` functions receive no `Python` token, and `run` borrows the interpreter mutably. A `Host` implementation cannot name the interpreter, so it cannot enter it. No run-time check is necessary. A second `Interpreter::new` returns an error.

A Rust function that Python calls receives a `Python` token and can call Python again. The table of functions gives shared references (`Fn`), so a nested call does not create two mutable references.

No lock and no critical section is held during a call to `Host`. Each `Host` function can suspend the program.

## Modules in Rust

A `Module` is a constant table of names and values. It stays in flash. The interpreter allocates one module object with a `__getattr__` function that searches the table, and it creates a function object when a script reads the name. Rust does not know the layout of a MicroPython structure. There is no registration of single functions at run time, because no test showed a need for it.

## Risks

- **Conservative scan.** A C compiler can keep only an interior pointer to an object. The collector then frees a live object. MicroPython has this risk on all its ports. The C interface keeps the address of the block until the end of the call (`micropython_keep_alive`). `mise run test-stress` collects at each allocation, also in a release build.
- **Register collection.** The code is different on each architecture. The tests force a collection at each allocation, and run on the emulated targets that the README lists.
- **Stack limit.** MicroPython checks the stack only at some calls. `interface/recursion.h` and `micropython_check_stack` add the checks that are missing for recursion in C and for large arrays on the stack. The margin between two checks is a constant, not a proof.
- **Memory after an error.** An old word on the stack can look like a pointer. It keeps an object alive that nothing uses, and all objects that this object refers to. This is safe, but the memory can stay in use until the word changes.
- **Another stack.** A program can call Python from a coroutine that it started inside `run`. The scan would then read unrelated memory. `protect` returns `Error::Stack` if the stack pointer is not in the range that `run` set. A coroutine stack that is itself in this range defeats the check.
- **Lost interpreter.** A program can free a coroutine stack without `Drop`. The mark "active" stays set. `Interpreter::recover` clears it. This function is `unsafe`, because Rust cannot check that no code of the lost interpreter can run again.
- **Hostile scripts.** A fault in the C code can corrupt memory. This API does not prevent it.
