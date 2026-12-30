# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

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
