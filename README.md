# micropython: embed Python in Rust, from microcontrollers to desktops

[![crates.io](https://img.shields.io/crates/v/micropython.svg)](https://crates.io/crates/micropython)
[![docs.rs](https://img.shields.io/docsrs/micropython)](https://docs.rs/micropython)
[![CI](https://github.com/AlixANNERAUD/micropython_rust/actions/workflows/ci.yml/badge.svg)](https://github.com/AlixANNERAUD/micropython_rust/actions/workflows/ci.yml)
[![codecov](https://codecov.io/gh/AlixANNERAUD/micropython_rust/graph/badge.svg)](https://codecov.io/gh/AlixANNERAUD/micropython_rust)
[![vulnerabilities](https://vulnerabilites.anneraud.fr/badges/b14211e32cdccfe5c2eeb118fd498a9c.svg)](https://vulnerabilites.anneraud.fr/public/82aa15285f5dc431f7339b4c8e013741)
[![no_std](https://img.shields.io/badge/no__std-no%20alloc-success)](https://github.com/AlixANNERAUD/micropython_rust/blob/main/documentation/reference/features.md)
[![MSRV 1.85](https://img.shields.io/badge/MSRV-1.85-informational)](#installation)
[![License: MIT OR Apache-2.0](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue.svg)](#license)

> [!NOTE]
> **Version 0.3, with MicroPython 1.29.0.** The API can change before version 1.0.

**Run Python scripts inside your Rust program. No `unsafe` to use the API, no operating system, no allocator needed.**
`micropython` embeds the [MicroPython](https://micropython.org) interpreter in Rust firmware and applications. It is a
safe `no_std` API for scripting on a microcontroller (ESP32, STM32 and other Cortex-M, RISC-V), on a desktop or in a
web browser. Your program gives the interpreter a buffer, a place to print and the Rust functions that scripts can call.
You can then change a script without a new firmware build. This is an independent project, not a part of the
MicroPython project.

**[Try it in your browser](https://alixanneraud.github.io/micropython_rust/)**: the page runs the interpreter in
WebAssembly.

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
| Safety | Python objects cannot leave the scope of the interpreter: the compiler refuses it. A Python exception is a Rust `Error` |
| Memory | One buffer that you supply, and a part of the stack that you limit. No global allocator |
| Build | Cargo and a C compiler for your target. No Python, `make`, `bindgen` or network |
| Input and output | Only through your `Host` implementation: text, files, network, clocks and sleep |
| Control | The interpreter calls your `poll` function while a script runs. It can stop the script or raise `KeyboardInterrupt` in it, but not in the middle of one long operation in C, such as a sort of a large list |
| Targets | Cortex-M, RISC-V, Xtensa (ESP32), WebAssembly and Linux. Microcontrollers are tested in emulation only, not on real hardware. Cortex-M0+ and Cortex-M33 are only built. Safari is not tested. A program for a web page needs `unsafe` to declare its imports and exports. See [the status of each target](https://github.com/AlixANNERAUD/micropython_rust/blob/main/documentation/reference/targets.md) |

## Why embed MicroPython in Rust?

Firmware in Rust is fast and safe, but each change needs a build and an update of the device. Scripts solve this for
the parts that change often: rules, test sequences, user automation, plugins. Many people already know Python, and
MicroPython is a Python made for small devices. Its C API uses raw pointers, a global state and non-local jumps. This
project puts a safe Rust API in front of it.

- **No dangling Python objects.** A handle ends with its scope, and the garbage collector finds each live handle.
- **Rust functions as Python modules.** A module is a constant table that stays in flash. With the feature `dynamic-modules`, your program can give it at its first `import`.
- **Objects with methods.** A class is a constant table too. An object is the class and one number.
- **Python modules as bytecode.** With the feature `bytecode`, a module that you compile on your computer stays in flash. This needs one `unsafe` promise: that the file is the output of `mpy-cross`.
- **Tasks in a script.** With the feature `asyncio`, a script runs several tasks with `async` and `await`. With `socket` too, its tasks use network connections with streams.
- **A Python prompt.** With the feature `interactive`, your program offers `>>>` on a serial port or on a web page.
- **A network for scripts.** With the feature `socket`, a script uses `socket`, and your program decides each connection.
- **You keep control.** Stop a script, or yield to other tasks, from one function.
- **It adapts to your program.** The crates depend on no operating system, async runtime or hardware crate.
- **You pay for what you use.** All [Cargo features](https://github.com/AlixANNERAUD/micropython_rust/blob/main/documentation/reference/features.md) are off by default.

## Installation

You need Rust 1.85 or later and a C compiler for your target, such as `arm-none-eabi-gcc` for Cortex-M. In the folder
of your program:

```sh
cargo add micropython
```

The [tutorial](https://github.com/AlixANNERAUD/micropython_rust/blob/main/documentation/tutorials/first-script.md) starts from an empty folder.

| Crate | What it is |
| --- | --- |
| `micropython` | The safe API. Use this one |
| `micropython-sys` | The MicroPython sources, the build script and a small C interface |

## Documentation

- **Tutorial:** [how to embed Python in a Rust program](https://github.com/AlixANNERAUD/micropython_rust/blob/main/documentation/tutorials/first-script.md), from an empty folder.
- **How-to guides:** [bare metal](https://github.com/AlixANNERAUD/micropython_rust/blob/main/documentation/how-to/run-on-bare-metal.md),
  [web browser](https://github.com/AlixANNERAUD/micropython_rust/blob/main/documentation/how-to/run-in-a-web-browser.md),
  [import files](https://github.com/AlixANNERAUD/micropython_rust/blob/main/documentation/how-to/import-files.md),
  [Python modules in Rust](https://github.com/AlixANNERAUD/micropython_rust/blob/main/documentation/how-to/write-a-module.md),
  [stop a script](https://github.com/AlixANNERAUD/micropython_rust/blob/main/documentation/how-to/stop-a-script.md) and [more](https://github.com/AlixANNERAUD/micropython_rust/blob/main/documentation/README.md#how-to-guides).
- **Reference:** [the Python that a script can use](https://github.com/AlixANNERAUD/micropython_rust/blob/main/documentation/reference/language.md),
  [features and sizes](https://github.com/AlixANNERAUD/micropython_rust/blob/main/documentation/reference/features.md), [limits](https://github.com/AlixANNERAUD/micropython_rust/blob/main/documentation/reference/limits.md),
  [targets](https://github.com/AlixANNERAUD/micropython_rust/blob/main/documentation/reference/targets.md). The API is on [docs.rs](https://docs.rs/micropython).
- **Explanation:** [design](https://github.com/AlixANNERAUD/micropython_rust/blob/main/DESIGN.md), [threat model](https://github.com/AlixANNERAUD/micropython_rust/blob/main/documentation/explanation/threat-model.md) and
  [alternatives](https://github.com/AlixANNERAUD/micropython_rust/blob/main/documentation/explanation/alternatives.md): PyO3, RustPython, Rhai, Lua and others.

## Is it safe to run untrusted scripts?

No. **Run only scripts that you trust.** The API protects your Rust program from its own mistakes, with one exception:
it cannot check that the stack is as large as `Limits::stack` says. If the stack is smaller and has no guard, a deep
recursion of a script overwrites other memory. A script that you do not trust can corrupt memory. One such fault has no
workaround ([issue 15](https://github.com/AlixANNERAUD/micropython_rust/issues/15)). The known faults have the label
[`upstream`](https://github.com/AlixANNERAUD/micropython_rust/issues?q=label%3Aupstream). Read the [threat
model](https://github.com/AlixANNERAUD/micropython_rust/blob/main/documentation/explanation/threat-model.md).

## Contributing

Issues and pull requests are welcome. Read [`DESIGN.md`](https://github.com/AlixANNERAUD/micropython_rust/blob/main/DESIGN.md) first. If you find a memory fault, do not publish
the details in an issue. Send a
[private report](https://github.com/AlixANNERAUD/micropython_rust/security/advisories/new).

## License

The code of this project has the license [MIT](https://github.com/AlixANNERAUD/micropython_rust/blob/main/LICENSE-MIT) or [Apache-2.0](https://github.com/AlixANNERAUD/micropython_rust/blob/main/LICENSE-APACHE), at your option. The
MicroPython sources in `micropython-sys` keep their own licenses, mostly MIT. [`NOTICE`](https://github.com/AlixANNERAUD/micropython_rust/blob/main/NOTICE) lists them.

---

Developed by [Alix ANNERAUD](https://alix.anneraud.fr).
