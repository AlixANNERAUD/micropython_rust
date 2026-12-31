# Threat model

This page says what the crates protect against, and what they do not protect against.

**Run only scripts that you trust.** A script that you do not trust can corrupt the memory of your program. The crates
are not a sandbox.

## What the crates protect against

**Mistakes of your Rust program.** You write no `unsafe` code, except to call `Interpreter::recover` or
`Bytecode::new`. A program for a web browser also declares its own imports and exports, which needs `unsafe`. The compiler
refuses a program that keeps a Python object too long, or that gives it to another thread. A Python exception comes to
Rust as a value. A panic of your code does not unwind into C.

**Usual faults of a script.** These are the faults of a script that is wrong, not of a script that attacks:

| Fault | Result |
| --- | --- |
| Endless loop | `Host::poll` can interrupt or stop it |
| Recursion with no end | `RuntimeError`, if `Limits::stack` is correct |
| Too much memory | `MemoryError` |
| Exception | `Error::Exception` in Rust |

**Reach of a script.** A script reaches your program and your hardware only through your `Host` and your modules. It
has no access to files, network, pins, random numbers or environment variables by itself. With the feature
`environment`, a script can read each variable that `Host::environment_variable` gives: give no secret that the script
must not see.

## What the crates do not protect against

**Faults in the C code of MicroPython.** MicroPython is C code for programs that trust their scripts. Some of
its functions call a method of the script while they hold the address of a list. A short script can then make the
program crash or change its memory. The project has no workaround:
[issue 15](https://github.com/AlixANNERAUD/micropython_rust/issues/15). Other faults can exist. The project works
around the faults that it knows where it can, and lists them as issues with the label
[`upstream`](https://github.com/AlixANNERAUD/micropython_rust/issues?q=label%3Aupstream).

**Bytecode that `mpy-cross` did not make.** MicroPython checks only the header of [bytecode](../how-to/run-bytecode.md).
Wrong data can corrupt memory, also without an attack. With `Bytecode::new`, which is `unsafe`, your program promises
that the data is correct. A script cannot load bytecode, not from a file and not from `bytes`.

**Paths of files.** A script chooses the paths that `Files::open` receives, also absolute paths. Your program decides
what the script can read: see [how to import files](../how-to/import-files.md). With the feature `files`, a script can
also write, remove and rename files, and list directories: see [how to let a script open files](../how-to/give-files-to-scripts.md).

**Addresses of a network.** With the feature `socket`, a script chooses each host and port that `Sockets::connect`,
`Sockets::bind` and `Sockets::send_to` receive, also addresses of your local network. Your program decides which
connections a script can make and accept: see
[how to give a script network access](../how-to/give-network-access.md).

**Time and memory of an attack.** One long operation in C does not call `poll`. Memory can stay in use after
`Error::Memory`. See [the limits](../reference/limits.md).

**Wrong values from your program.** The crate cannot check `Limits::stack`. A value that is too large permits a stack
overflow.

## If you must run scripts that you do not trust

Put the interpreter where a corrupted memory cannot cause damage: for example in a separate process with few rights,
or on a separate microcontroller. The crates give no such isolation. Other projects do: see
[the alternatives](alternatives.md).

## Report a fault

If a script makes the program crash, do not publish the script. Send a
[private report](https://github.com/AlixANNERAUD/micropython_rust/security/advisories/new).
