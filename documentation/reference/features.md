# Features and sizes

## Cargo features

All features are off by default. `micropython` and `micropython-sys` have the same names.

| Feature | What it adds | Added flash, `thumbv7em-none-eabihf` (bytes) |
| --- | --- | --- |
| `import` | `import` of Python files that the host supplies, and `Python::run_file` | TO MEASURE |
| `float` | `float` in single precision, and the `/` operator | TO MEASURE |
| `big-integers` | Integers of any size | TO MEASURE |
| `extended-language` | Slices, f-strings, `%` with strings, `bytearray`, `async`, `await` and `:=` | TO MEASURE |
| `extended-methods` | More methods of `str` and `bytes`, the operator methods of a class, `__setattr__`, `__delattr__` and `NotImplemented`: see [the language page](language.md) | TO MEASURE |
| `json` | The module `json`, and with it the module `io` | TO MEASURE |
| `math` | The module `math`. It enables `float` | TO MEASURE |
| `time` | The module `time`. `time.time()` also needs `big-integers` | TO MEASURE |
| `sys` | The module `sys` | TO MEASURE |
| `input` | The function `input()` | TO MEASURE |

## Sizes of a program with no feature

The program starts the interpreter and runs a small script. In the repository, `mise run measure` gives the numbers of
`thumbv7em` and, with the Espressif tools, of the ESP32-S3. It does not measure the RISC-V targets: the programs
`size` and `measure` of `emulation/` give these numbers.

| Target | Flash (bytes) | Static RAM (bytes) | Smallest heap (bytes) | Stack (bytes) |
| --- | --- | --- | --- | --- |
| `thumbv7em-none-eabihf` | TO MEASURE | TO MEASURE | TO MEASURE | TO MEASURE |
| `riscv32imac-unknown-none-elf` | TO MEASURE | TO MEASURE | TO MEASURE | TO MEASURE |
| `riscv32imafc-unknown-none-elf` | TO MEASURE | TO MEASURE | TO MEASURE | TO MEASURE |
| `xtensa-esp32s3-none-elf` | TO MEASURE | TO MEASURE | TO MEASURE | TO MEASURE |

- **Flash:** the code and the constants that the interpreter adds to the program.
- **Static RAM:** the variables of the interpreter outside the heap and the stack.
- **Smallest heap:** the smallest buffer in which the script runs.
- **Stack:** the largest number of bytes of the stack that the script uses.

A larger script needs more heap and can need more stack. See
[how to choose the heap and the stack](../how-to/choose-heap-and-stack.md).
