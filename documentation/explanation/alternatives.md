# Choose between this crate and other projects

There are many ways to run scripts in a Rust program. This page compares them.

Checked on 30 December 2026, in the documentation and the source of each project.

| Project | Scripts in | Without `std` | Good to know |
| --- | --- | --- | --- |
| **micropython** | Python (the subset of MicroPython) | Yes, and without an allocator | C interpreter, compiled by Cargo. Also runs in WebAssembly |
| [PyO3](https://github.com/PyO3/pyo3) | Python (CPython) | Work in progress | Embeds an installed CPython, normally as a shared library. Also makes Python extension modules in Rust |
| [RustPython](https://github.com/RustPython/RustPython) | Python 3 | [Not yet](https://github.com/RustPython/RustPython/issues/6372) | Interpreter in Rust. Also runs in WebAssembly |
| [Monty](https://github.com/pydantic/monty) | Python (a subset) | No | Sandbox in Rust for untrusted code, with resource limits, snapshots and worker processes |
| [pocketpy](https://github.com/pocketpy/pocketpy) | Python 3 | Needs the C standard library | C11 interpreter for game scripting. [`pocketpy-sys`](https://crates.io/crates/pocketpy-sys) has raw Rust bindings |
| [Small Python](https://github.com/soasme/small-python) | Python 3, without the standard library | No | C11 interpreter, compiled by Cargo, with its own Rust API. Can run untrusted code in a separate process |
| [Rhai](https://github.com/rhaiscript/rhai) | Rhai, similar to JavaScript and Rust | Yes, with an allocator | Interpreter in Rust, made for Rust programs |
| [mlua](https://github.com/mlua-rs/mlua) | Lua 5.1 to 5.5, LuaJIT, Luau | No | Uses an installed Lua, or compiles it. Supports `async` |
| [`ports/embed`](https://github.com/micropython/micropython/tree/master/ports/embed) of MicroPython | Python (the subset of MicroPython) | Yes, but its default output calls `printf` | Official C package. You write the Rust bindings, and generate the sources with `make` and Python |

## When to choose another project

- **PyO3**: you need all of CPython, or packages such as NumPy.
- **RustPython**: you want a Python interpreter in Rust on a desktop or in a browser.
- **Monty** or **Small Python**, with their worker processes: you do not trust the scripts.
- **pocketpy**: you write a game or an application in C or C++.
- **Rhai**: the scripts do not have to be Python, and you want no C code.
- **mlua**: you or your users prefer Lua, on a system with `std`.
- **`ports/embed`**: you write C, or you need full control of the configuration.
- The [official MicroPython firmware](https://micropython.org/download/): Python is the main program of the device.

## When to choose this crate

Rust is the main program, the scripts are Python and the device is small.
