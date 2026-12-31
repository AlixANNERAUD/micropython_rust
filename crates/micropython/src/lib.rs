//! Safe Rust API to embed the MicroPython interpreter in a `no_std` program.
//!
//! The program gives the interpreter a heap ([`Interpreter::new`]), its functions as Python modules
//! ([`Interpreter::register`]) and a connection to its environment ([`Host`]). It uses Python in
//! the closure of [`Interpreter::run`], through a [`Python`] token:
//!
//! ```
//! use core::mem::MaybeUninit;
//! use micropython::{
//!     Arguments, Error, Function, Host, Interpreter, Limits, Module, Object, Python, Value,
//! };
//!
//! /// Only `write` is required.
//! struct Console;
//!
//! impl Host for Console {
//!     fn write(&mut self, text: &[u8]) {
//!         print!("{}", String::from_utf8_lossy(text));
//!     }
//! }
//!
//! /// A Rust function that a script can call.
//! fn celsius<'python>(
//!     python: Python<'python>,
//!     arguments: Arguments<'_, 'python>,
//! ) -> Result<Object<'python>, Error<'python>> {
//!     let fahrenheit: i32 = arguments.get(0)?.extract()?;
//!     python.object((fahrenheit - 32) * 5 / 9)
//! }
//!
//! const SENSOR: Module = Module {
//!     name: "sensor",
//!     entries: &[
//!         ("LIMIT", Value::Integer(30)),
//!         ("celsius", Value::Function(Function(&celsius))),
//!     ],
//! };
//!
//! fn is_hot<'python>(python: Python<'python>, measured: i32) -> Result<bool, Error<'python>> {
//!     python.execute("import sensor\nprint('The limit is', sensor.LIMIT)")?;
//!     python.set_global("measured", measured)?;
//!     python.evaluate("sensor.celsius(measured) > sensor.LIMIT")?.extract()
//! }
//!
//! let mut heap = [MaybeUninit::uninit(); 32 * 1024];
//! let mut interpreter = Interpreter::new(&mut heap, Limits::default())?;
//! interpreter.register(&SENSOR)?;
//! let hot = interpreter.run(&mut Console, |mut python| {
//!     // An error is a Python object, so it stays in this closure.
//!     is_hot(python, 95).unwrap_or_else(|error| {
//!         // Write the error where the script prints, with its traceback.
//!         let _ = error.write_traceback(&mut python);
//!         false
//!     })
//! });
//! assert!(hot);
//! # Ok::<(), micropython::SetupError>(())
//! ```
//!
//! # Safety
//!
//! The API needs no `unsafe` code in the program. A program for a web page needs it only to declare
//! its own imports and exports. The compiler refuses a program that uses an [`Object`] outside
//! its scope or on another thread. The unsafe functions are [`Interpreter::recover`] and, with the
//! feature `bytecode`, `Bytecode::new`.
//!
//! The crate protects the program from its own mistakes. It does not make a hostile script safe: a
//! fault in the C code of MicroPython can corrupt memory.
//!
//! One assumption on the program stays: the stack must be as large as [`Limits::stack`] says. The
//! crate cannot check it. If the stack is smaller and has no guard, a deep recursion of a script
//! overwrites other memory.
//!
//! # Cargo features
//!
//! All features are off by default.
//!
//! | Feature | Python |
//! | --- | --- |
//! | `import` | `import` of files, and `Python::run_file` |
//! | `files` | Function `open` and the object of an open file, module `io`, and functions of `os` for files and directories |
//! | `float` | `float` |
//! | `big-integers` | Integers of any size |
//! | `json` | Module `json` |
//! | `math` | Module `math`. It enables `float` |
//! | `time` | Module `time`. `time.time()` also needs `big-integers` |
//! | `sys` | Module `sys` |
//! | `input` | Function `input()` |
//! | `extended-language` | Slices, f-strings, `%` with strings, `bytearray`, `async`, `await` and `:=` |
//! | `extended-methods` | More methods of `str` and `bytes`, and more special methods of a class |
//! | `random` | Module `random` and `os.urandom`, with the numbers of [`Host::random`] |
//! | `environment` | `os.getenv`, with the variables of [`Host::environment_variable`] |
//! | `dynamic-modules` | `import` of the modules that [`Host::module`] gives |
//! | `bytecode` | [`Host::module`] can also give the output of `mpy-cross`. It enables `dynamic-modules` |
//! | `struct` | Module `struct` |
//! | `collections` | Module `collections`: `namedtuple`, `deque` and `OrderedDict` |
//! | `asyncio` | Module `asyncio`: tasks of a script, with streams if `socket` is on. It enables `bytecode`, `extended-language` and `time` |
//! | `array` | Module `array` and `memoryview` |
//! | `binascii` | Module `binascii` |
//! | `hashlib` | Module `hashlib`, with `sha256` only |
//! | `heapq` | Module `heapq` |
//! | `re` | Module `re`: regular expressions |
//! | `interactive` | `Python::needs_more_lines` and `Python::execute_interactive`, for a Python prompt |
//! | `socket` | Module `socket`, with the network of [`Host::sockets`] |
//!
//! # Guides
//!
//! The [documentation] has a tutorial, how-to guides, the Python that a script can use, and the
//! status of each target. Microcontrollers are tested in emulation only, not on real hardware.
//!
//! [documentation]: https://github.com/AlixANNERAUD/micropython_rust/blob/main/documentation/README.md
//!
//! # Limitations
//!
//! - Only one interpreter can exist at a time.
//! - A stop from [`Host::poll`] ends all nested calls, and a script cannot catch it. One long
//!   operation in C does not call `poll`.
//! - After [`Error::Memory`], some memory can stay in use for some time.
//! - `-flto` in `CFLAGS` is not supported: the code after a Python exception can then be wrong.

#![no_std]
// docs.rs sets `docsrs`. Each item then shows the feature that it needs.
#![cfg_attr(docsrs, feature(doc_cfg))]

#[cfg(feature = "bytecode")]
mod bytecode;
mod class;
mod convert;
mod error;
mod files;
mod host;
mod interpreter;
mod module;
mod object;
mod python;
mod sockets;

#[cfg(feature = "bytecode")]
pub use bytecode::Bytecode;
pub use class::{Class, Member, Method};
pub use convert::{FromObject, ToObject};
pub use error::{Error, ExceptionKind, MemoryPlace};
pub use files::{FileNumber, Files, OpenMode, PathKind, SeekFrom, Status};
pub use host::{Control, ErrorNumber, Host, Input};
pub use interpreter::{Interpreter, Limits, SetupError};
pub use module::{Arguments, Callable, Function, Module, ModuleSource, Value};
pub use object::{Items, Object};
pub use python::Python;
pub use sockets::{SocketKind, SocketNumber, Sockets};

#[cfg(doctest)]
mod documentation;
