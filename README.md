# micropython: embed Python in Rust, from microcontrollers to desktops

[![crates.io](https://img.shields.io/crates/v/micropython.svg)](https://crates.io/crates/micropython)
[![docs.rs](https://img.shields.io/docsrs/micropython)](https://docs.rs/micropython)
[![CI](https://github.com/AlixANNERAUD/micropython_rust/actions/workflows/ci.yml/badge.svg)](https://github.com/AlixANNERAUD/micropython_rust/actions/workflows/ci.yml)
[![codecov](https://codecov.io/gh/AlixANNERAUD/micropython_rust/graph/badge.svg)](https://codecov.io/gh/AlixANNERAUD/micropython_rust)
[![vulnerabilities](https://vulnerabilites.anneraud.fr/badges/b14211e32cdccfe5c2eeb118fd498a9c.svg)](https://vulnerabilites.anneraud.fr/public/82aa15285f5dc431f7339b4c8e013741)
[![no_std](https://img.shields.io/badge/no__std-no%20alloc-success)](DESIGN.md)
[![MSRV 1.85](https://img.shields.io/badge/MSRV-1.85-informational)](#installation)
[![License: MIT OR Apache-2.0](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue.svg)](#license)

> [!NOTE]
> **In development.** The crates are not on crates.io, so the commands of the [installation](#installation) do not work
> yet. The API can change.

**Run Python scripts inside your Rust program. No `unsafe` in your code, no operating system, no allocator needed.**
`micropython` embeds the [MicroPython](https://micropython.org) interpreter in Rust firmware and applications. It is a
safe `no_std` API for scripting on a microcontroller (ESP32, STM32 and other Cortex-M, RISC-V) or on a desktop. Your
program gives the interpreter a buffer, a place to print and the Rust functions that scripts can call. You can then
change a script without a new firmware build. This is an independent project, not a part of the MicroPython project.

```rust
use core::mem::MaybeUninit;
use micropython::{
    Arguments, Error, Function, Host, Interpreter, Limits, Module, Object, Python, SetupError, Value,
};

/// What the interpreter gets from the program. Only `write` is required.
struct Console;

impl Host for Console {
    fn write(&mut self, text: &[u8]) {
        // On a microcontroller, send `text` to a serial port, a display or a log.
        print!("{}", String::from_utf8_lossy(text));
    }
}

/// A Rust function that scripts can call.
fn temperature<'python>(
    python: Python<'python>,
    _arguments: Arguments<'_, 'python>,
) -> Result<Object<'python>, Error<'python>> {
    python.object(21)
}

/// A Python module in flash: `import board`.
const BOARD: Module = Module {
    name: "board",
    entries: &[
        ("LIMIT", Value::Integer(30)),
        ("temperature", Value::Function(Function(&temperature))),
    ],
};

const SCRIPT: &str = "
import board

if board.temperature() < board.LIMIT:
    print('The temperature is', board.temperature())
";

fn main() -> Result<(), SetupError> {
    let mut heap = [MaybeUninit::uninit(); 16 * 1024];
    let mut interpreter = Interpreter::new(&mut heap, Limits::default())?;
    interpreter.register(&BOARD)?;

    interpreter.run(&mut Console, |mut python| {
        if let Err(error) = python.execute(SCRIPT) {
            // Write the error where the script prints, with its traceback.
            let _ = error.write_traceback(&mut python);
        }
    });
    Ok(())
}
```

| At a glance | |
| --- | --- |
| Interpreter | MicroPython v1.29.0, unchanged C sources in the crate |
| Safety | Handles to Python objects cannot leave the scope of the interpreter: the compiler refuses it. A Python exception is a Rust `Error` |
| Memory | One buffer that you supply. No global allocator |
| Build | Cargo and a C compiler for your target. No Python, `make`, `bindgen` or network |
| Input and output | Only through your `Host` implementation: text, files, clocks and sleep |
| Control | The interpreter calls your `poll` function while a script runs. It can stop the script |
| Planned targets | Cortex-M, RISC-V, Xtensa (ESP32) and Linux ([see the plan](#which-microcontrollers-are-planned)) |

## Why embed MicroPython in Rust?

Firmware in Rust is fast and safe, but each change needs a build and an update of the device. Scripts solve this for
the parts that change often: rules, test sequences, user automation, plugins. Many people already know Python, and
MicroPython is a Python made for small devices. Its C API uses raw pointers, a global state and non-local jumps. This
project puts a safe Rust API in front of it.

- **No dangling Python objects.** Each handle has a lifetime that ends with the call of `run`. The garbage collector
  finds each live handle, wherever Rust stores it.
- **No jump across Rust code.** MicroPython raises exceptions with a non-local jump, like `longjmp`. The C interface
  catches each jump before it reaches a Rust frame, and Rust gets a `Result`.
- **Rust functions as Python modules.** A module is a constant table that stays in flash. Its functions can call Python
  again.
- **You keep control.** The interpreter calls `poll` at an interval that you set. If `poll` asks for a stop, the script
  ends at that call, even if it catches all exceptions. One long operation in C does not call `poll`.
- **It can run beside other tasks.** `poll` is a normal, synchronous function. To yield in `poll`, run the interpreter in a
  coroutine or in a task of a real-time operating system.
- **It adapts to your program.** The crates depend on no operating system, async runtime or hardware crate. Each
  function of `Host` that a small program does not need has a default.
- **You pay for what you use.** All Cargo features are off by default. The build generates the MicroPython tables for
  your features only.

[`DESIGN.md`](DESIGN.md) explains how this works and lists the risks.

## Installation

```sh
cargo add micropython
```

Select the [features](#cargo-features) that your scripts need:

```sh
cargo add micropython --features import,float
```

You need Rust 1.85 or later and a C compiler for your target, such as `arm-none-eabi-gcc` for Cortex-M. The ESP32 and
the ESP32-S3 also need the [Rust toolchain of Espressif](https://github.com/esp-rs/espup).

| Crate | What it is |
| --- | --- |
| `micropython` | The safe API. Use this one |
| `micropython-sys` | The MicroPython sources, the build script and a small C interface |

## Cargo features

All features are off by default.

| Feature | What a script gets |
| --- | --- |
| `import` | `import` of Python files that your `Host` supplies. Your program can also run a script file |
| `float` | Floating-point numbers in single precision, and the `/` operator. Without it, use `//` |
| `big-integers` | Integers of any size. Without it, an integer has one bit less than a machine word (31 bits on a 32-bit target), and a larger result raises `OverflowError` |
| `extended-language` | Slices (`text[1:3]`), f-strings, `%` formatting, `bytearray`, `async` and `await`, and the `:=` operator |
| `extended-methods` | `str.count`, `splitlines`, `partition` and `encode`, `bytes.decode`, the operator methods of a class such as `__mul__` and `__radd__`, `__setattr__`, `__delattr__` and `NotImplemented`. Adds 2.8 kB of flash on a Cortex-M4F |
| `json` | The `json` module |
| `math` | The `math` module. Enables `float` |
| `time` | The `time` module: sleep and ticks. `time.time()` also needs `big-integers` |
| `sys` | The `sys` module |
| `input` | The `input()` function |

## What Python can a script use?

MicroPython implements Python 3.4 and
[parts of later versions](https://docs.micropython.org/en/latest/genrst/index.html). These crates start from its
smallest configuration, because flash and RAM have priority. Scripts have functions, closures, classes, generators,
exceptions, comprehensions, `with`, lists, tuples, dictionaries and sets.

Without the feature `extended-language`, a script has no slices, f-strings, `%` formatting (use `str.format`),
`bytearray`, `async` and `await`, or the `:=` operator. Without the feature `extended-methods`, `str` has no `count`,
`splitlines`, `partition` or `encode`, `bytes` has no `decode`, and the operator methods of a class work only for `+`,
`-` and the comparisons. Multiple inheritance, threads, native code emitters and `.mpy` files are never available. The modules of MicroPython for hardware, such as `machine`, are not included: you decide which
hardware a script can reach, and you give it Rust functions for that.

## Which microcontrollers are planned?

| Target | Example hardware | Planned check |
| --- | --- | --- |
| `thumbv6m-none-eabi` | Cortex-M0+: RP2040 | Build |
| `thumbv7em-none-eabihf` | Cortex-M4F and M7: STM32F4, STM32H7, nRF52840 | Build, and run in QEMU |
| `thumbv8m.main-none-eabihf` | Cortex-M33: STM32U5, nRF5340, RP2350 | Build |
| `riscv32imac-unknown-none-elf` | ESP32-C6, ESP32-H2 | Build, and run in QEMU |
| `riscv32imafc-unknown-none-elf` | ESP32-P4 and other RISC-V cores with floating-point registers | Build, and run in QEMU |
| `xtensa-esp32s3-none-elf` | ESP32-S3 | Build |
| `xtensa-esp32-none-elf` | ESP32 | Build |
| `x86_64-unknown-linux-gnu` | Linux desktops and servers | Full test suite |

This table is the plan. It is not a list of tested targets.

## Is it safe to run untrusted scripts?

No. The API protects the Rust program from its own mistakes. It does not make a hostile script safe, because a fault in
the C code of the interpreter can corrupt memory.

The limits that you set (heap, stack and `poll`) are for scripts with errors, such as an endless loop.

## Alternatives: PyO3, RustPython, Rhai, Lua and others

Checked on 30 December 2026, in the documentation and the source of each project.

| Project | Scripts in | Without `std` | Good to know |
| --- | --- | --- | --- |
| **micropython** | Python (the subset of MicroPython) | Yes, and without an allocator | C interpreter, compiled by Cargo |
| [PyO3](https://github.com/PyO3/pyo3) | Python (CPython) | Work in progress | Embeds an installed CPython, normally as a shared library. Also makes Python extension modules in Rust |
| [RustPython](https://github.com/RustPython/RustPython) | Python 3 | [Not yet](https://github.com/RustPython/RustPython/issues/6372) | Interpreter in Rust. Also runs in WebAssembly |
| [Monty](https://github.com/pydantic/monty) | Python (a subset) | No | Sandbox in Rust for untrusted code, with resource limits, snapshots and worker processes |
| [pocketpy](https://github.com/pocketpy/pocketpy) | Python 3 | Needs the C standard library | C11 interpreter for game scripting. [`pocketpy-sys`](https://crates.io/crates/pocketpy-sys) has raw Rust bindings |
| [Small Python](https://github.com/soasme/small-python) | Python 3, without the standard library | No | C11 interpreter, compiled by Cargo, with its own Rust API. Can run untrusted code in a separate process |
| [Rhai](https://github.com/rhaiscript/rhai) | Rhai, similar to JavaScript and Rust | Yes, with an allocator | Interpreter in Rust, made for Rust programs |
| [mlua](https://github.com/mlua-rs/mlua) | Lua 5.1 to 5.5, LuaJIT, Luau | No | Uses an installed Lua, or compiles it. Supports `async` |
| [`ports/embed`](https://github.com/micropython/micropython/tree/master/ports/embed) of MicroPython | Python (the subset of MicroPython) | Yes, but its default output calls `printf` | Official C package. You write the Rust bindings, and generate the sources with `make` and Python |

- Choose **PyO3** if you need all of CPython, or packages such as NumPy.
- Choose **RustPython** if you want a Python interpreter in Rust on a desktop or in a browser.
- Choose **Monty** or **Small Python**, with their worker processes, if you do not trust the scripts.
- Choose **pocketpy** if you write a game or an application in C or C++.
- Choose **Rhai** if the scripts do not have to be Python and you want no C code.
- Choose **mlua** if you or your users prefer Lua, on a system with `std`.
- Choose **`ports/embed`** if you write C, or if you need full control of the configuration.
- Choose the [official MicroPython firmware](https://micropython.org/download/) if Python is the main program of the
  device.
- Choose **micropython** if Rust is the main program, the scripts are Python and the device is small.

## Frequently asked questions

**How do I embed Python in a Rust program?** Add `micropython`, implement `Host::write`, create an `Interpreter` with a
buffer and call `run`, as in the example at the top of this page. You do not install Python.

**Does it work without `std` and without an allocator?** Yes, this is the main purpose. Both crates are `no_std`. The
heap of the interpreter is a buffer that you supply.

**Can a script block my firmware?** Yes, with one long operation in C, because it does not call `poll`. Your `poll`
can stop a loop in Python: the interpreter counts loop iterations and function calls, and calls `poll` at the interval
that you set. Interrupts run as usual. Other tasks run during a script only if your program can switch tasks. For that,
use a real-time operating system, or a coroutine that yields in `poll`.

**Can I use packages from PyPI, such as NumPy?** Not packages with compiled extensions: they are for CPython. A package
in pure Python works only if it uses the subset of MicroPython.

**Can I run two interpreters at the same time?** No. The state of MicroPython is global, so a second
`Interpreter::new` returns an error. You can start a new interpreter after you drop the first one.

**Is this an official MicroPython project?** No. This project has no relation to the MicroPython project.

## Contributing

Issues and pull requests are welcome. Read [`DESIGN.md`](DESIGN.md) first. If you find a memory fault, do not publish
the details in an issue. Send a
[private report](https://github.com/AlixANNERAUD/micropython_rust/security/advisories/new).

## License

The code of this project has the license [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option. The
MicroPython sources in `micropython-sys` keep their own licenses, mostly MIT. [`NOTICE`](NOTICE) lists them.

---

Developed by [Alix ANNERAUD](https://alix.anneraud.fr).
