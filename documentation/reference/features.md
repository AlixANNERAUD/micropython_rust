# Features and sizes

## Cargo features

All features are off by default. `micropython` and `micropython-sys` have the same names.

| Feature | What it adds | Added flash, `thumbv7em-none-eabihf` (bytes) |
| --- | --- | --- |
| `import` | `import` of Python files that the host supplies, and `Python::run_file` | 1,408 |
| `files` | The function `open`, the object of an open file, and the module `io` | 3,752 |
| `float` | `float` in single precision, and the `/` operator | 6,768 |
| `big-integers` | Integers of any size | 5,068 |
| `extended-language` | Slices, f-strings, `%` with strings, `bytearray`, `async`, `await` and `:=` | 7,092 |
| `extended-methods` | More methods of `str` and `bytes`, the operator methods of a class, `__setattr__`, `__delattr__` and `NotImplemented`: see [the language page](language.md) | 2,808 |
| `json` | The module `json`, and with it the module `io` | 3,892 |
| `math` | The module `math`. It enables `float`, and the size includes `float` | 13,908 |
| `time` | The module `time`. `time.time()` also needs `big-integers` | 1,762 |
| `sys` | The module `sys` | 856 |
| `input` | The function `input()` | 176 |
| `random` | The module `random` and `os.urandom`, with the numbers of `Host::random`. It also needs 13 bytes of static RAM | 1,096 |
| `environment` | `os.getenv`, with the variables of `Host::environment_variable` | 292 |
| `dynamic-modules` | `import` of the Rust modules that `Host::module` gives | 388 |
| `bytecode` | `Host::module` can also give the output of `mpy-cross`: see [how to run bytecode](../how-to/run-bytecode.md). It enables `dynamic-modules`, and the size includes `dynamic-modules` | 1,904 |

## Sizes of a program with no feature

The program starts the interpreter and runs a small script. In the repository, `mise run measure` gives the numbers of
`thumbv7em` and, with the Espressif tools, of the ESP32-S3. It does not measure the RISC-V targets: the programs
`size` and `measure` of `emulation/` give these numbers.

| Target | Flash (bytes) | Static RAM (bytes) | Smallest heap (bytes) | Stack (bytes) |
| --- | --- | --- | --- | --- |
| `thumbv7em-none-eabihf` | 76,502 | 432 | 2,112 | 888 |
| `riscv32imac-unknown-none-elf` | 90,088 | 432 | 2,112 | 1,008 |
| `riscv32imafc-unknown-none-elf` | 90,088 | 432 | 2,112 | 1,008 |
| `xtensa-esp32s3-none-elf` | 77,174 | 432 | 2,112 | 1,424 |

- **Flash:** the code and the constants that the interpreter adds to the program.
- **Static RAM:** the variables of the interpreter outside the heap and the stack.
- **Smallest heap:** the smallest buffer in which the script runs.
- **Stack:** the largest number of bytes of the stack that the script uses.

A larger script needs more heap and can need more stack. See
[how to choose the heap and the stack](../how-to/choose-heap-and-stack.md).
