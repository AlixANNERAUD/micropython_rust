# Features and sizes

## Cargo features

All features are off by default. `micropython` and `micropython-sys` have the same names.

| Feature | What it adds | Added flash, `thumbv7em-none-eabihf` (bytes) |
| --- | --- | --- |
| `import` | `import` of Python files that the host supplies, and `Python::run_file` | 2,588 |
| `files` | The function `open`, the object of an open file, the module `io`, and the module `os` with its functions for files and directories | 6,136 |
| `float` | `float` in single precision, and the `/` operator | 6,766 |
| `big-integers` | Integers of any size | 5,068 |
| `extended-language` | Slices, f-strings, `%` with strings, `bytearray`, `async`, `await` and `:=` | 7,340 |
| `extended-methods` | More methods of `str` and `bytes`, the operator methods of a class, `__setattr__`, `__delattr__` and `NotImplemented`: see [the language page](language.md) | 2,852 |
| `json` | The module `json`, and with it the module `io` | 3,890 |
| `math` | The module `math`. It enables `float`, and the size includes `float` | 13,910 |
| `time` | The module `time`. `time.time()` also needs `big-integers` | 1,812 |
| `sys` | The module `sys` | 828 |
| `input` | The function `input()` | 212 |
| `random` | The module `random` and `os.urandom`, with the numbers of `Host::random`. It also needs 13 bytes of static RAM | 1,112 |
| `environment` | `os.getenv`, with the variables of `Host::environment_variable` | 804 |
| `dynamic-modules` | `import` of the Rust modules that `Host::module` gives | 944 |
| `bytecode` | `Host::module` can also give the output of `mpy-cross`: see [how to run bytecode](../how-to/run-bytecode.md). It enables `dynamic-modules`, and the size includes `dynamic-modules` | 2,616 |
| `struct` | The module `struct` | 2,124 |
| `collections` | The module `collections`: `namedtuple`, `deque` and `OrderedDict` | 2,104 |
| `asyncio` | The module `asyncio`: see [how to run several tasks](../how-to/run-several-tasks.md). It enables `bytecode`, `extended-language` and `time`, and the size includes them. With `socket`, it has [streams](../how-to/use-connections-in-tasks.md). It also needs 12 bytes of static RAM | 14,476 |
| `array` | The module `array` and `memoryview`. With `extended-language` also slice assignment. With both features, `array` adds 1,364 bytes to `extended-language` | 2,756 |
| `binascii` | The module `binascii`: hexadecimal, base 64 and CRC-32 | 1,292 |
| `hashlib` | The module `hashlib`, with `sha256` only | 1,320 |
| `heapq` | The module `heapq`: `heappush`, `heappop` and `heapify` | 664 |
| `re` | The module `re`: regular expressions. See [the limits](language.md) | 3,648 |
| `interactive` | `Python::needs_more_lines` and `Python::execute_interactive`: see [how to offer a Python prompt](../how-to/offer-a-prompt.md). The size includes a call of each function | 760 |
| `socket` | The module `socket`, with the network of `Host::sockets`: see [how to give a script network access](../how-to/give-network-access.md). It also needs 8 bytes of static RAM | 5,080 |

The sizes of two features together can be smaller than their sum, because some of them use the same code. For example,
`import`, `files`, `environment` and `dynamic-modules` all contain the check of UTF-8 text.

The module `asyncio` itself takes 2,892 of these bytes. On an emulated Cortex-M4, `import asyncio` needs about 2.7 KB
of heap, and a script with three tasks, `gather` and `wait_for` runs in 5 KB.

With both `asyncio` and `socket`, the streams of `asyncio` add 1,756 bytes of flash and no static RAM. A script takes
heap for them only from their first use: about 1.7 KB. A client that connects, writes and reads a line runs in 5.5 KB.
A server and a client in one script run in 9 KB of heap, with a stack limit of 3 KB.

## Sizes of a program with no feature

The program starts the interpreter and runs a small script. In the repository, `mise run measure` gives the numbers of
`thumbv7em` and, with the Espressif tools, of the ESP32-S3. It does not measure the RISC-V targets: the programs
`size` and `measure` of `emulation/` give these numbers.

| Target | Flash (bytes) | Static RAM (bytes) | Smallest heap (bytes) | Stack (bytes) |
| --- | --- | --- | --- | --- |
| `thumbv7em-none-eabihf` | 77,188 | 480 | 2,112 | 928 |
| `riscv32imac-unknown-none-elf` | 91,044 | 480 | 2,112 | 1,048 |
| `riscv32imafc-unknown-none-elf` | 91,040 | 480 | 2,112 | 1,048 |
| `xtensa-esp32s3-none-elf` | 77,822 | 480 | 2,112 | 1,456 |

- **Flash:** the code and the constants that the interpreter adds to the program.
- **Static RAM:** the variables of the interpreter outside the heap and the stack.
- **Smallest heap:** the smallest buffer in which the script runs.
- **Stack:** the largest number of bytes of the stack that the script uses.

A larger script needs more heap and can need more stack. See
[how to choose the heap and the stack](../how-to/choose-heap-and-stack.md).
