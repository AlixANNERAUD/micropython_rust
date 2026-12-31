# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.3.2+micropython.1.29.0](https://github.com/AlixANNERAUD/micropython_rust/compare/v0.3.1+micropython.1.29.0...v0.3.2+micropython.1.29.0) - 2026-12-31

### Added

- add the modules hashlib and heapq ([#111](https://github.com/AlixANNERAUD/micropython_rust/pull/111)) ([#111](https://github.com/AlixANNERAUD/micropython_rust/pull/111))
- add the module re ([#114](https://github.com/AlixANNERAUD/micropython_rust/pull/114))

## [0.3.1+micropython.1.29.0](https://github.com/AlixANNERAUD/micropython_rust/compare/v0.3.0+micropython.1.29.0...v0.3.1+micropython.1.29.0) - 2026-12-31

### Added

- add the streams of asyncio for TCP connections ([#103](https://github.com/AlixANNERAUD/micropython_rust/pull/103))

### Documentation

- say how to use network connections in tasks ([#104](https://github.com/AlixANNERAUD/micropython_rust/pull/104))
- publish the example page ([#107](https://github.com/AlixANNERAUD/micropython_rust/pull/107))
- measure the sizes again ([#105](https://github.com/AlixANNERAUD/micropython_rust/pull/105))

## [0.3.0+micropython.1.29.0](https://github.com/AlixANNERAUD/micropython_rust/compare/v0.2.0+micropython.1.29.0...v0.3.0+micropython.1.29.0) - 2026-12-31

The versions before this one have faults that let a script crash the program or write outside the heap. This version
corrects them: see "Fixed". Update if you run scripts that you do not trust.

A program that uses only the crate `micropython` needs no change. All new features are off by default. The page
[Features](https://github.com/AlixANNERAUD/micropython_rust/blob/v0.3.0%2Bmicropython.1.29.0/documentation/reference/features.md) gives the size of each one.

### Added

- Feature `dynamic-modules`: `Host::module` gives a Rust module when a script imports it. ([#57](https://github.com/AlixANNERAUD/micropython_rust/pull/57))
- Feature `bytecode`: a program can give a module that `mpy-cross` compiled. The code stays in flash. `Bytecode::new` is
  `unsafe`, because MicroPython does not verify bytecode. ([#61](https://github.com/AlixANNERAUD/micropython_rust/pull/61))
- `Class`, `Member` and `Method`: a program gives scripts objects with methods in Rust. ([#71](https://github.com/AlixANNERAUD/micropython_rust/pull/71), [#76](https://github.com/AlixANNERAUD/micropython_rust/pull/76))
- Feature `asyncio`: a script runs several tasks with `async` and `await`. ([#84](https://github.com/AlixANNERAUD/micropython_rust/pull/84), [#85](https://github.com/AlixANNERAUD/micropython_rust/pull/85))
- Feature `socket`: a script uses TCP and UDP. The program implements the new trait `Sockets` and decides each connection.
  There is no `ssl`. ([#100](https://github.com/AlixANNERAUD/micropython_rust/pull/100), [#101](https://github.com/AlixANNERAUD/micropython_rust/pull/101), [#102](https://github.com/AlixANNERAUD/micropython_rust/pull/102))
- Feature `interactive`: `Python::needs_more_lines` and `Python::execute_interactive`, for a Python prompt. ([#93](https://github.com/AlixANNERAUD/micropython_rust/pull/93))
- Features `struct` and `collections`: the modules `struct` and `collections`, with `namedtuple`, `deque` and
  `OrderedDict`. ([#77](https://github.com/AlixANNERAUD/micropython_rust/pull/77))
- Features `array` and `binascii`: the modules `array` and `binascii`, and `memoryview`. ([#87](https://github.com/AlixANNERAUD/micropython_rust/pull/87))

### Changed

- **Breaking, only for `micropython-sys`:** the structure `Functions` has the new fields `module` and `socket`.
  ([#57](https://github.com/AlixANNERAUD/micropython_rust/pull/57), [#100](https://github.com/AlixANNERAUD/micropython_rust/pull/100))
- Very large code raises `SyntaxError: too complex to compile`, for example a call with 256 arguments. The page
  [Limits](https://github.com/AlixANNERAUD/micropython_rust/blob/v0.3.0%2Bmicropython.1.29.0/documentation/reference/limits.md) gives each limit. ([#99](https://github.com/AlixANNERAUD/micropython_rust/pull/99))
- `break` and `continue` in the `else` block of `async for` raise `SyntaxError`. ([#98](https://github.com/AlixANNERAUD/micropython_rust/pull/98))
- More than 65,535 names in one interpreter raise `RuntimeError`. ([#73](https://github.com/AlixANNERAUD/micropython_rust/pull/73))
- An instance of a class as an item of a `bytearray` raises `TypeError`, also for a subclass of `int`. ([#83](https://github.com/AlixANNERAUD/micropython_rust/pull/83))
- `f(*x)` does not call `x.__len__`. ([#94](https://github.com/AlixANNERAUD/micropython_rust/pull/94))

### Fixed

Each of these faults could crash the program or damage its memory:

- A call with `*` or `**` and an argument that changes or gives a wrong length. ([#94](https://github.com/AlixANNERAUD/micropython_rust/pull/94))
- A repeated text, or a `join` or a `replace`, with a length that does not fit in a machine word. ([#94](https://github.com/AlixANNERAUD/micropython_rust/pull/94))
- A `write` after a far `seek` of `BytesIO` or `StringIO`. ([#94](https://github.com/AlixANNERAUD/micropython_rust/pull/94))
- A `bytearray` that grows while a function uses its items. ([#83](https://github.com/AlixANNERAUD/micropython_rust/pull/83))
- A set that the script uses again after the `MemoryError` of `add`. ([#70](https://github.com/AlixANNERAUD/micropython_rust/pull/70))
- A new name in a copy of the dictionary of a built-in module. ([#75](https://github.com/AlixANNERAUD/micropython_rust/pull/75))
- A call with 256 arguments or more, and other counts that the bytecode cannot hold. ([#99](https://github.com/AlixANNERAUD/micropython_rust/pull/99))
- `break` or `continue` in the `else` block of `async for`. ([#98](https://github.com/AlixANNERAUD/micropython_rust/pull/98))
- Coroutines of the program that end their calls in the wrong order. This now stops the process with a trap. ([#60](https://github.com/AlixANNERAUD/micropython_rust/pull/60))

These faults gave a wrong result:

- After 65,535 names, a function could get the name of another variable. ([#73](https://github.com/AlixANNERAUD/micropython_rust/pull/73))
- `[] * n` with a very large `n` did not end. ([#94](https://github.com/AlixANNERAUD/micropython_rust/pull/94))

## [0.2.0+micropython.1.29.0](https://github.com/AlixANNERAUD/micropython_rust/compare/v0.1.1...v0.2.0+micropython.1.29.0) - 2026-12-31

The page [How to move from version 0.1 to version 0.2](https://github.com/AlixANNERAUD/micropython_rust/blob/v0.2.0%2Bmicropython.1.29.0/documentation/how-to/move-from-0.1-to-0.2.md) gives each change that a program
needs.

### Changed

- **Breaking:** the functions for files are in the new trait `Files`, and no longer in `Host`. A program gives them in
  `Host::files`. Each open file has a number. ([#42](https://github.com/AlixANNERAUD/micropython_rust/pull/42))
- **Breaking:** `Host::poll` gives a `Control`, and `Host::read_input` gives an `Input`. ([#49](https://github.com/AlixANNERAUD/micropython_rust/pull/49))
- **Breaking:** `Error::Memory` has a `MemoryPlace`: the file, the line and the function in which the heap was full.
  ([#48](https://github.com/AlixANNERAUD/micropython_rust/pull/48))
- **Breaking:** `Limits` has the new field `sleep_interval`. ([#44](https://github.com/AlixANNERAUD/micropython_rust/pull/44))
- **Breaking:** the C interface of `micropython-sys` has new functions, and some functions have other arguments.

### Added

- Feature `files`: a script can use `open`, the module `io`, and `os.listdir`, `os.ilistdir`, `os.stat`, `os.mkdir`,
  `os.remove`, `os.rmdir` and `os.rename`. ([#43](https://github.com/AlixANNERAUD/micropython_rust/pull/43), [#54](https://github.com/AlixANNERAUD/micropython_rust/pull/54))
- Feature `random`: the module `random` and `os.urandom`, with the numbers of `Host::random`. ([#47](https://github.com/AlixANNERAUD/micropython_rust/pull/47))
- Feature `environment`: `os.getenv`, with the variables of `Host::environment_variable`. ([#47](https://github.com/AlixANNERAUD/micropython_rust/pull/47))
- `Control::Interrupt` raises `KeyboardInterrupt` in a script, as Control+C does. The script can catch it.
  ([#49](https://github.com/AlixANNERAUD/micropython_rust/pull/49))
- A function of the host for files, input or random numbers can give `NOT_READY`. The interpreter calls `Host::poll`, then
  it calls the function again. ([#42](https://github.com/AlixANNERAUD/micropython_rust/pull/42), [#47](https://github.com/AlixANNERAUD/micropython_rust/pull/47), [#49](https://github.com/AlixANNERAUD/micropython_rust/pull/49))
- `Limits::sleep_interval` selects the longest call of `Host::sleep`, so that a processor can sleep for a longer time.
  ([#44](https://github.com/AlixANNERAUD/micropython_rust/pull/44))
- In the example `desktop`, a script can open files, use directories and get Control+C. ([#54](https://github.com/AlixANNERAUD/micropython_rust/pull/54), [#56](https://github.com/AlixANNERAUD/micropython_rust/pull/56))

### Fixed

- A script can use the memory again after it catches a `MemoryError`. Before, an old address on the stack could keep the
  memory in use. The page about limits gives the cases that have no guarantee. ([#53](https://github.com/AlixANNERAUD/micropython_rust/pull/53))
- If the stack of a coroutine was an array in the stack of the program, a call from the coroutine could free objects that
  were in use. If the collector cannot read each function that waits, such a call now gives `Error::Stack`. ([#53](https://github.com/AlixANNERAUD/micropython_rust/pull/53))

## [0.1.1] - 2026-12-30

### Changed

- The path of an imported file can have 255 bytes on a 64-bit target. The limit was 127 bytes. It does not change on a
  32-bit target.
- The documentation of `Host::write` says how to collect the output of a script.

### Fixed

- `time.sleep` measures the time with `Host::monotonic`, so a late return of `Host::sleep` does not make it longer.
- `input()` ends a line at `\n`, `\r` or `\r\n`. It kept the `\r`, and a `\r` alone did not end a line.
- A UTF-8 byte order mark at the start of a file does not cause an error.
- An import with a path that is too long raises `RuntimeError: path too long`. The exception had no text.

## [0.1.0] - 2026-12-30

The first version.

### Added

- `micropython`: a safe API to run MicroPython v1.29.0 in a `no_std` program. The API needs no
  `unsafe` code in the program, no allocator and no Python installation. A program for a web page needs `unsafe` to
  declare its imports and exports.
  - A `Host` gives the output, the time, the files and the stop of a script.
  - Scripts call Rust functions and closures, and Rust calls Python functions.
  - An exception, a full heap or a deep recursion of a script becomes an `Error`.
  - An optional feature for each part of the language and for each module. All features are off by default.
- `micropython-sys`: the C sources of MicroPython, a build script that needs only a C compiler, and the C interface.
- Targets: Arm Cortex-M, RISC-V, ESP32, ESP32-S3, WebAssembly in a web browser, and 64-bit Linux computers. No
  microcontroller target is tested on real hardware. The page `documentation/reference/targets.md` gives the tests of
  each target.
- Workarounds for faults of MicroPython v1.29.0. Each one has an
  [issue](https://github.com/AlixANNERAUD/micropython_rust/issues?q=label%3Aupstream).
