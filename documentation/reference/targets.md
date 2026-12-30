# Targets

The status of a target is one of these:

- **Tested in emulation only:** the tests run in an emulator, not on real hardware.
- **Tested on the host:** the tests run on a computer of this architecture.
- **Tested in Node and in browsers:** the tests run in Node, Chrome and Firefox.
- **Builds, not run:** continuous integration builds the crates and runs no test.

No microcontroller target is tested on real hardware.

| Target | Example hardware | C compiler | Status |
| --- | --- | --- | --- |
| `thumbv6m-none-eabi` | Cortex-M0+: RP2040 | `arm-none-eabi-gcc` | Builds, not run |
| `thumbv7em-none-eabihf` | Cortex-M4F and M7: STM32F4, STM32H7, nRF52840 | `arm-none-eabi-gcc` or Clang | Tested in emulation only (QEMU, Cortex-M4F, GCC and Clang) |
| `thumbv8m.main-none-eabihf` | Cortex-M33: STM32U5, nRF5340, RP2350 | `arm-none-eabi-gcc` | Builds, not run |
| `riscv32imac-unknown-none-elf` | ESP32-C6, ESP32-H2 | `riscv64-unknown-elf-gcc` | Tested in emulation only (QEMU) |
| `riscv32imafc-unknown-none-elf` | ESP32-P4 | `riscv64-unknown-elf-gcc` | Tested in emulation only (QEMU) |
| `xtensa-esp32s3-none-elf` | ESP32-S3 | `xtensa-esp32s3-elf-gcc` | Tested in emulation only (Espressif QEMU) |
| `xtensa-esp32-none-elf` | ESP32 | `xtensa-esp32-elf-gcc` | Tested in emulation only (Espressif QEMU) |
| `x86_64-unknown-linux-gnu` | Linux computers | GCC or Clang | Tested on the host |
| `aarch64-unknown-linux-gnu` | Linux computers | GCC or Clang | Tested on the host, not in continuous integration |
| `wasm32-unknown-unknown` | Web browsers and Node | Clang 19 or later | Tested in Node and in browsers, not in Safari |

The build needs Rust 1.85 or later. The Xtensa targets need the Rust toolchain of Espressif and `-Zbuild-std=core`.

A web browser must support the older format of WebAssembly exceptions: Chrome 95, Firefox 100, Safari 15.2 or
later.

A target that is not in the table, such as `riscv32imc-unknown-none-elf` (ESP32-C3) or `thumbv7m-none-eabi`
(Cortex-M3), is not tested, and continuous integration does not build it.

macOS: not built and not tested. Windows is not supported. UEFI on x86_64 is not supported.
