# Choose between this crate and other projects

There are many ways to run scripts in a Rust program. This page compares them, with facts and with measurements.

Checked on 31 December 2026, in the documentation and the source of each project.

| Project | Scripts in | Without `std` | Good to know |
| --- | --- | --- | --- |
| **micropython** | Python (the subset of MicroPython) | Yes, and without an allocator | C interpreter, compiled by Cargo. Also runs in WebAssembly. One interpreter at a time |
| [PyO3](https://github.com/PyO3/pyo3) | Python (CPython) | Work in progress | Embeds an installed CPython, normally as a shared library. Also makes Python extension modules in Rust |
| [RustPython](https://github.com/RustPython/RustPython) | Python 3 | [Not yet](https://github.com/RustPython/RustPython/issues/6372) | Interpreter in Rust. Also runs in WebAssembly |
| [Monty](https://github.com/pydantic/monty) | Python (a subset) | No | Sandbox in Rust for untrusted code, with resource limits, snapshots and worker processes |
| [pocketpy](https://github.com/pocketpy/pocketpy) | Python 3 | Needs the C standard library | C11 interpreter for game scripting. [`pocketpy-sys`](https://crates.io/crates/pocketpy-sys) has raw Rust bindings |
| [Small Python](https://github.com/soasme/small-python) | Python 3, without the standard library | No | C11 interpreter, compiled by Cargo, with its own Rust API. Can run untrusted code in a separate process |
| [Rhai](https://github.com/rhaiscript/rhai) | Rhai, similar to JavaScript and Rust | Yes, with an allocator | Interpreter in Rust, made for Rust programs. Also runs in WebAssembly |
| [mlua](https://github.com/mlua-rs/mlua) | Lua 5.1 to 5.5, LuaJIT, Luau | No | Uses an installed Lua, or compiles it. Supports `async` |
| [Wasmi](https://github.com/wasmi-labs/wasmi) | No scripts: WebAssembly modules, from Rust, C and other languages | Yes, with an allocator | Interpreter in Rust. Each change of a module needs a compiler |
| [`ports/embed`](https://github.com/micropython/micropython/tree/master/ports/embed) of MicroPython | Python (the subset of MicroPython) | Yes, but its default output calls `printf` | Official C package. You write the Rust bindings, and generate the sources with `make` and Python |

## When to choose another project

- **PyO3**: you need all of CPython, or packages such as NumPy.
- **RustPython**: you want a Python interpreter in Rust on a desktop or in a browser.
- **Monty** or **Small Python**, with their worker processes: you do not trust the scripts.
- **pocketpy**: you write a game or an application in C or C++.
- **Rhai**: the scripts do not have to be Python, and you want no C code.
- **mlua**: you or your users prefer Lua, or speed is more important than Python, on a system with `std`.
- **Wasmi**: the users of your program can compile their code.
- **`ports/embed`**: you write C, or you need full control of the configuration.
- The [official MicroPython firmware](https://micropython.org/download/): Python is the main program of the device.

## When to choose this crate

Rust is the main program, the scripts are Python and the device or the download is small.

## Size on a microcontroller

Of the projects above that interpret scripts, only this crate, Rhai and `ports/embed` work without `std`. This table
compares this crate with Rhai on a Cortex-M4F (`thumbv7em-none-eabihf`). `ports/embed` has the same interpreter as this
crate.

Each program runs the same small script: a function with a loop, a list, a dictionary and one line of output.

| Program | Flash (bytes) | Heap (bytes) | Stack (bytes) |
| --- | --- | --- | --- |
| micropython, no feature | 77,188 | 2,112 | 928 |
| Rhai, with its core and array packages | 490,342 | 38,496 | 5,692 |
| Rhai, with its array package only, `opt-level = "z"` | 317,610 | 19,926 | 5,556 |

- The second Rhai program is the smallest that we found. It has no function for strings.
- Both Rhai programs have no floating point, no modules, no closures and integers of 32 bits.
- The heap of this crate is the smallest buffer that is sufficient. The heap of Rhai is the largest sum of its
  allocations at one time, without the losses of an allocator.

For the size of each feature of this crate, see [the features](../reference/features.md).

## Size in WebAssembly

Each module gets a script from JavaScript, runs it and gives a number to JavaScript. The target is
`wasm32-unknown-unknown`.

| Module | Size (bytes) | After `gzip -9` (bytes) |
| --- | --- | --- |
| micropython, with `float` and `extended-language` | 229,815 | 74,808 |
| Rhai, with `no_std`, `no_time` and `only_i32` | 1,460,142 | 397,478 |
| Monty | 7,918,410 | 2,732,172 |
| RustPython, without the standard library | 10,775,501 | 3,449,899 |

- With `opt-level = "z"`, the module with Rhai has 1,086,390 bytes, and 328,897 bytes after `gzip -9`.
- RustPython and Monty have more of Python than this crate: see [the language](../reference/language.md).

## Speed

This crate is made for a small size, not for speed. This table gives the time of three scripts in milliseconds, on a
desktop computer with an Apple processor and Linux. Less is better.

| Engine | Function calls | Loop | List |
| --- | --- | --- | --- |
| Lua 5.4, with mlua | 7 | 10 | 8 |
| CPython 3.13 | 19 | 46 | 18 |
| **micropython** | 34 | 68 | 27 |
| Monty | 39 | 65 | 49 |
| RustPython | 73 | 124 | 60 |
| Rhai | 162 | 156 | 128 |

- **Function calls**: `fibonacci(27)`, with recursion.
- **Loop**: the sum of `number % 7` for two million numbers.
- **List**: the prime numbers below 300,000, with a list of 300,000 values.

Three small scripts do not predict the speed of your scripts. A microcontroller gives other times. Measure your own
scripts before you choose a project for its speed.

## How we measured

- Versions: micropython 0.3.0, Rhai 1.28.0, mlua 0.12.3, RustPython 0.6.0, Monty 1.7.0, CPython 3.13.5.
- All programs use `lto = true` and `codegen-units = 1`. The programs for the two size tables use `opt-level = "s"`,
  unless the row gives another value. The programs for the speed use the default of the release profile, 3.
- The Cortex-M4F programs ran in QEMU, and the modules in Node. Each gave the correct result.
- The modules did not go through `wasm-opt`.
- Each time is the shortest of 10 runs. It includes the start of the engine and the compilation of the script.
- The features of each engine are the default ones, unless this page gives others. For the speed, this crate has the
  features `float` and `extended-language`.
