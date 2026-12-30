# Targets

The status of a target is "tested in emulation", "tested on the host" or "builds, not run". No target is tested on
real hardware.

| Target | Example hardware | C compiler | Status |
| --- | --- | --- | --- |
| `thumbv7em-none-eabihf` | Cortex-M4F and M7: STM32F4, STM32H7, nRF52840 | `arm-none-eabi-gcc` or Clang | TO MEASURE |
| `thumbv8m.main-none-eabihf` | Cortex-M33: STM32U5, nRF5340, RP2350 | `arm-none-eabi-gcc` | TO MEASURE |
| `riscv32imac-unknown-none-elf` | ESP32-C6, ESP32-H2 | `riscv64-unknown-elf-gcc` | TO MEASURE |
| `riscv32imafc-unknown-none-elf` | ESP32-P4 | `riscv64-unknown-elf-gcc` | TO MEASURE |
| `xtensa-esp32s3-none-elf` | ESP32-S3 | `xtensa-esp32s3-elf-gcc` | TO MEASURE |
| `xtensa-esp32-none-elf` | ESP32 | `xtensa-esp32-elf-gcc` | TO MEASURE |
| `x86_64-unknown-linux-gnu` | Linux computers | GCC or Clang | TO MEASURE |
| `aarch64-unknown-linux-gnu` | Linux computers | GCC or Clang | TO MEASURE |

The build needs Rust 1.85 or later. The Xtensa targets need the Rust toolchain of Espressif and `-Zbuild-std=core`.

macOS: not built and not tested. Windows is not supported. UEFI on x86_64 is not supported.
