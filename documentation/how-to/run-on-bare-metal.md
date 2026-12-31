# How to run scripts on bare metal

This page shows how to add the interpreter to firmware with no operating system. Microcontrollers are tested in
emulation only, not on real hardware. Cortex-M0+ and Cortex-M33 are only built. See
[the targets and their status](../reference/targets.md).

## 1. Give Cargo a C compiler for your target

The build compiles MicroPython with the [`cc`](https://docs.rs/cc) crate. No C library is necessary.

| Target | What to do |
| --- | --- |
| `thumbv6m-none-eabi`, `thumbv7em-none-eabihf`, `thumbv8m.main-none-eabihf` | Install `arm-none-eabi-gcc`. `cc` finds it |
| `riscv32imac-unknown-none-elf`, `riscv32imafc-unknown-none-elf` | Install `riscv64-unknown-elf-gcc`. `cc` finds it |
| `xtensa-esp32s3-none-elf`, `xtensa-esp32-none-elf` | Install the toolchain of Espressif with [`espup`](https://github.com/esp-rs/espup), and load its `export-esp.sh`. Build with `-Zbuild-std=core` |

Do not put `-flto` in `CFLAGS`: it is [not supported](../reference/limits.md#restrictions-of-the-build).

## 2. Write the host and run a script

The interpreter gives the output of the script to `Host::write`. In this example, the program sends it to a function,
for example the write function of a serial port. `write_traceback` writes the traceback of an error to the same place:
give it `&mut python`, which writes to `Host::write`. It needs no memory of the heap.

```rust,no_run
use core::mem::MaybeUninit;

use micropython::{Host, Interpreter, Limits, SetupError};

struct Serial<Output: FnMut(&[u8])>(Output);

impl<Output: FnMut(&[u8])> Host for Serial<Output> {
    fn write(&mut self, text: &[u8]) {
        (self.0)(text);
    }
}

pub fn run_script(
    heap: &mut [MaybeUninit<u8>],
    send: impl FnMut(&[u8]),
    script: &str,
) -> Result<(), SetupError> {
    let mut interpreter = Interpreter::new(heap, Limits::default())?;
    interpreter.run(&mut Serial(send), |mut python| {
        if let Err(error) = python.execute(script) {
            // This fails only in a function of the host.
            let _ = error.write_traceback(&mut python);
        }
    });
    Ok(())
}
```

## 3. Give the memory

- **Heap.** `heap` can be a local array of `main` or a static buffer. For a static buffer with no `unsafe` code, use
  a macro of your hardware crate. On Cortex-M, with the feature `critical-section-single-core` of `cortex-m`:
  `cortex_m::singleton!(: [MaybeUninit<u8>; 16 * 1024] = [MaybeUninit::uninit(); 16 * 1024])`.
- **Stack.** Set `Limits::stack` to fit the stack of your firmware. The default on a 32-bit target is 8 KB, which
  permits about 28 nested calls on Cortex-M4F: see [the depth of calls](../reference/limits.md#depth-of-calls).

See [how to choose the heap and the stack](choose-heap-and-stack.md).

On Cortex-M, with the crate `cortex-m-rt`, `main` gives the memory and calls `run_script`:

```rust,ignore
#[cortex_m_rt::entry]
fn main() -> ! {
    let heap = cortex_m::singleton!(: [MaybeUninit<u8>; 16 * 1024] = [MaybeUninit::uninit(); 16 * 1024]).unwrap();
    // `send` is the write function of your serial port.
    run_script(heap, send, "print('Hello')").unwrap();
    loop {}
}
```

## 4. Give the clock and the input, if scripts need them

A firmware has no clock that the crate can find. With the feature `time`, implement `Host::monotonic` and
`Host::sleep`. With the feature `input`, implement `Host::read_input`. Give `Input::NotReady` if the serial port has no
byte: the interpreter then calls `Host::poll`, which can
[stop or interrupt the script](stop-a-script.md).

## 5. Link

Your firmware supplies its panic handler, its start code and its linker script, as for each `no_std` program. No C
library is necessary. The C code defines [global names](../reference/limits.md#names-that-the-c-archives-define).
