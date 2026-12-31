# Choose between this crate and other projects

There are many ways to run scripts in a Rust program. This page compares them, with facts and with measurements.

Checked on 31 December 2026, in the documentation and the source of each project.

| Project | Scripts in | Without `std` | Good to know |
| --- | --- | --- | --- |
| **micropython** | Python (the subset of MicroPython) | Yes, and without an allocator | C interpreter, compiled by Cargo. Also runs in WebAssembly. One interpreter at a time |
| [PyO3](https://github.com/PyO3/pyo3) | Python (CPython) | Work in progress | Embeds an installed CPython, normally as a shared library. Also makes Python extension modules in Rust |
| [RustPython](https://github.com/RustPython/RustPython) | Python 3 | [Not yet](https://github.com/RustPython/RustPython/issues/6372) | Interpreter in Rust. Also runs in WebAssembly |
| [Monty](https://github.com/pydantic/monty) | Python (a subset) | No | Sandbox in Rust for untrusted code, with resource limits, snapshots and worker processes. Also runs in WebAssembly |
| [pocketpy](https://github.com/pocketpy/pocketpy) | Python 3 | Needs the C standard library | C11 interpreter for game scripting. [`pocketpy-sys`](https://crates.io/crates/pocketpy-sys) has raw Rust bindings. Also runs in WebAssembly |
| [Small Python](https://github.com/soasme/small-python) | Python 3, without the standard library | Needs the C standard library, and its safe Rust API needs `std` | C11 interpreter, compiled by Cargo, with its own Rust API. Can run untrusted code in a separate process. Has a WebAssembly package |
| [Rhai](https://github.com/rhaiscript/rhai) | Rhai, similar to JavaScript and Rust | Yes, with an allocator | Interpreter in Rust, made for Rust programs. Also runs in WebAssembly |
| [mlua](https://github.com/mlua-rs/mlua) | Lua 5.1 to 5.5, LuaJIT, Luau | No | Uses an installed Lua, or compiles it. Supports `async` and WebAssembly |
| [Wasmi](https://github.com/wasmi-labs/wasmi) | No scripts: WebAssembly modules, from Rust, C and other languages | Yes, with an allocator | Interpreter in Rust, a sandbox with a limit for the work of a module. Each change of a module needs a compiler |
| [`ports/embed`](https://github.com/micropython/micropython/tree/master/ports/embed) of MicroPython | Python (the subset of MicroPython) | Yes, but its default output calls `printf` | Official C package. You write the Rust bindings, and generate the sources with `make` and Python |

## When to choose this crate

Rust is the main program, the scripts are Python, you trust them, and the device or the download is small. This crate
is not a sandbox: see [the threat model](threat-model.md).

## When to choose another project

- **PyO3**: you need all of CPython, packages such as NumPy, or the speed of CPython.
- **RustPython**: you want a Python interpreter in Rust on a desktop or in a browser.
- **Monty**, or **Small Python** with its worker processes: you do not trust the scripts, and they are Python.
- **pocketpy**: you write a game or an application in C or C++.
- **Rhai**: the scripts do not have to be Python, and you want no C code. Rhai also has limits
  for scripts that you do not trust.
- **mlua**: you or your users prefer Lua, or speed is more important than Python, on a system with `std`.
- **Wasmi**: the users of your program can compile their code. Wasmi also limits code that you do not trust.
- **`ports/embed`**: you write C, or you need full control of the configuration.
- The [official MicroPython firmware](https://micropython.org/download/): Python is the main program of the device.

## Size on a microcontroller

This table compares this crate with Rhai, the other interpreter above that runs scripts without `std` and has a safe
Rust API. The target is a Cortex-M4F (`thumbv7em-none-eabihf`). Each program runs the same small script: a function
with a loop, a list, a dictionary and one line of output.

| Program | Flash (bytes) | Heap (bytes) | Stack (bytes) |
| --- | --- | --- | --- |
| **micropython**, no feature | 78,700 | 2,112 | 928 |
| Rhai, with its core and array packages | 353,798 | 39,236 | 5,548 |
| Rhai, with its array package only, no checks and no optimizer | 284,717 | 18,822 | 5,836 |
| Rhai, as above, with a script that a computer compiled before | 251,582 | 15,722 | 3,844 |

- The last program has no parser: it cannot run the source of a script. The others can.
- The Rhai programs use `no_std` and `no_time`. They have no floating point, no modules, no closures, no custom syntax,
  no line numbers in errors and integers of 32 bits. The program with this crate also has no floating point.
- The flash is the complete program, with its start and its output. [The features](../reference/features.md) gives
  77,188 bytes for this crate, because it gives only what the interpreter adds to a program.
- This crate also needs 480 bytes of static RAM.
- The heap of this crate is the smallest buffer that is sufficient. The heap of Rhai is the largest sum of its
  allocations at one time, without the losses of an allocator.

For the size of each feature of this crate, see [the features](../reference/features.md).

## Size in WebAssembly

Each module gets a script from JavaScript, runs it and gives a number to JavaScript. The target is
`wasm32-unknown-unknown`.

| Module | Size (bytes) | After `gzip -9` (bytes) |
| --- | --- | --- |
| **micropython**, with `float` and `extended-language` | 235,894 | 76,912 |
| Rhai, with its core package | 568,991 | 194,717 |
| Rhai, with all its standard packages | 1,102,266 | 330,087 |
| Monty | 6,716,206 | 2,395,062 |
| RustPython, without the standard library | 9,774,164 | 3,198,441 |

- RustPython and Monty have much more of Python than this crate. For the parts that this crate does not have, see
  [the language](../reference/language.md).
- The first Rhai module has no modules, no closures, no custom syntax, no optimizer and no line numbers in errors. Both
  use `no_std` and `no_time`, and have floating point and integers of 32 bits.
- We did not measure mlua, because it needs a C library for WebAssembly, nor pocketpy and Small Python.

## Speed

This crate is made for a small size, not for speed. This table gives the time of three scripts in milliseconds. A
smaller number is better. The programs ran with Linux in a virtual machine, on a computer with an Apple processor.

| Engine | Function calls | Loop | List |
| --- | --- | --- | --- |
| Lua 5.4, with mlua | 7 | 11 | 9 |
| CPython 3.13 | 19 | 46 | 18 |
| **micropython** | 34 | 67 | 27 |
| Monty | 39 | 65 | 49 |
| RustPython | 70 | 126 | 61 |
| Rhai, with its bytecode machine (`grain`) | 105 | 105 | 97 |
| Rhai | 162 | 152 | 129 |

- **Function calls**: `fibonacci(27)`, with recursion.
- **Loop**: the sum of `number % 7` for two million numbers.
- **List**: the prime numbers below 300,000, with a list of 300,000 values.

Three small scripts do not predict the speed of your scripts, and a microcontroller gives other times. Measure your own
scripts before you choose a project for its speed.

## How we measured

The programs are in [`comparison`](../../comparison), and `comparison/run.sh` prints the numbers of this page.
`tools/measure.sh` gives the numbers of this crate on a microcontroller.

- Versions: this crate 0.3.1, Rhai 1.28.0, mlua 0.12.3, RustPython 0.6.0, Monty 1.7.0, CPython 3.13.5, Rust 1.100.0.
- All programs use link-time optimization. The programs for the size tables use `opt-level = "z"`, and those for the
  speed use the default, 3. The program with this crate on the microcontroller uses `s`: `z` gives almost the same size.
- The modules did not go through `wasm-opt`.
- Each time is the shortest of 10 runs, and includes the start of the engine and the compilation of the script. The
  time of CPython does not include its start, approximately 15 ms.
- The features of each engine are the default ones, unless this page gives others. For the speed, this crate has the
  features `float` and `extended-language`.
