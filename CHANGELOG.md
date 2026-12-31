# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.2.0+micropython.1.29.0](https://github.com/AlixANNERAUD/micropython_rust/compare/v0.1.1...v0.2.0+micropython.1.29.0) - 2026-12-31

### Added

- [**breaking**] give the files of a host in a trait of their own ([#42](https://github.com/AlixANNERAUD/micropython_rust/pull/42))
- let a script open files ([#43](https://github.com/AlixANNERAUD/micropython_rust/pull/43))
- add random numbers and environment variables ([#47](https://github.com/AlixANNERAUD/micropython_rust/pull/47))
- [**breaking**] give the file and the line of a MemoryError ([#48](https://github.com/AlixANNERAUD/micropython_rust/pull/48))
- [**breaking**] raise KeyboardInterrupt in a script ([#49](https://github.com/AlixANNERAUD/micropython_rust/pull/49))
- [**breaking**] let a program select the longest call of sleep ([#44](https://github.com/AlixANNERAUD/micropython_rust/pull/44))
- add the functions of os for files and directories ([#54](https://github.com/AlixANNERAUD/micropython_rust/pull/54))

### Documentation

- say how to let a script open files ([#46](https://github.com/AlixANNERAUD/micropython_rust/pull/46))
- say how to interrupt a script ([#50](https://github.com/AlixANNERAUD/micropython_rust/pull/50))
- say how to move from version 0.1 to 0.2 ([#56](https://github.com/AlixANNERAUD/micropython_rust/pull/56))

### Fixed

- free the memory after a script catches a MemoryError ([#53](https://github.com/AlixANNERAUD/micropython_rust/pull/53))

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
