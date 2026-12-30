//! Startup, output and exit of each emulated machine. With the test in `jump.rs`, this is the only
//! `unsafe` code.
//!
//! The program has a function `crate::program`. Its result is the exit code of the emulator.

#![allow(unsafe_code)]
// Not each program of this package uses each function.
#![allow(dead_code, unused_imports)]

use core::fmt::{self, Write};
use core::panic::PanicInfo;

/// The number of bytes of the stack that `work` uses. It must be less than 16 KB.
#[inline(never)]
pub fn stack_used(work: impl FnOnce()) -> usize {
    const WINDOW: usize = 16 * 1024;
    const PATTERN: u32 = 0xA5A5_A5A5;
    let marker = 0u32;
    let top = core::hint::black_box(&raw const marker).addr();
    // Not the words just below the marker, which are the frame of this function.
    let words = (top - WINDOW..top - 256).step_by(4);
    for address in words.clone() {
        // SAFETY: The stack of each emulated machine has at least 16 KB free here, and no
        // value is there.
        unsafe { (address as *mut u32).write_volatile(PATTERN) };
    }
    work();
    let mut used = words.skip_while(|&address| {
        // SAFETY: As above. The words have a value.
        unsafe { (address as *const u32).read_volatile() == PATTERN }
    });
    used.next().map_or(256, |address| top - address)
}

/// Run the program. `black_box` keeps its code out of the caller: on Cortex-M, the floating-point
/// unit is off until the startup turns it on.
fn run() -> ! {
    exit(core::hint::black_box(crate::program as fn() -> i32)())
}

struct Console;

impl Write for Console {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        write(text.as_bytes());
        Ok(())
    }
}

pub fn print(arguments: fmt::Arguments) {
    // `Console` gives no error.
    let _ = Console.write_fmt(arguments);
}

macro_rules! println {
    ($($token:tt)*) => {
        $crate::platform::print(format_args!("{}\n", format_args!($($token)*)))
    };
}
pub(crate) use println;

#[panic_handler]
fn panic(information: &PanicInfo) -> ! {
    println!("FAIL: {information}");
    exit(2)
}

#[cfg(any(target_arch = "arm", target_arch = "riscv32"))]
mod semihosting {
    const WRITE_CHARACTER: usize = 0x03;
    const EXIT_EXTENDED: usize = 0x20;
    const APPLICATION_EXIT: usize = 0x20026;

    fn call(operation: usize, parameter: *const u8) {
        // SAFETY: These instructions are the semihosting call. The emulator only reads the memory
        // at `parameter`, which is valid.
        unsafe {
            #[cfg(target_arch = "arm")]
            core::arch::asm!("bkpt 0xab", inout("r0") operation => _, in("r1") parameter);
            #[cfg(target_arch = "riscv32")]
            core::arch::asm!(
                ".balign 16",
                ".option push",
                ".option norvc",
                "slli x0, x0, 0x1f",
                "ebreak",
                "srai x0, x0, 7",
                ".option pop",
                inout("a0") operation => _,
                in("a1") parameter,
            );
        }
    }

    pub fn write(text: &[u8]) {
        for byte in text {
            call(WRITE_CHARACTER, byte);
        }
    }

    pub fn exit(code: i32) -> ! {
        let block = [APPLICATION_EXIT, code as usize];
        call(EXIT_EXTENDED, block.as_ptr().cast());
        loop {
            core::hint::spin_loop();
        }
    }

    /// The processor comes here for each fault.
    #[unsafe(no_mangle)]
    extern "C" fn fault() -> ! {
        write(b"FAIL: processor fault\n");
        exit(3)
    }
}

#[cfg(any(target_arch = "arm", target_arch = "riscv32"))]
pub use semihosting::{exit, write};

#[cfg(target_arch = "arm")]
mod startup {
    // The first words of the flash: the stack, the reset function and the fault functions.
    core::arch::global_asm!(
        ".section .vectors, \"a\"",
        ".word _stack_top, reset, fault, fault, fault, fault, fault",
    );

    #[unsafe(no_mangle)]
    extern "C" fn reset() -> ! {
        // SAFETY: This address is the register that gives access to the floating-point unit. No
        // floating-point instruction ran before.
        unsafe {
            (0xE000_ED88 as *mut u32).write_volatile(0xF << 20);
            core::arch::asm!("dsb", "isb");
        }
        super::run()
    }
}

#[cfg(target_arch = "riscv32")]
mod startup {
    // Set the stack, turn the floating-point unit on (`mstatus.FS`) and set the fault function.
    core::arch::global_asm!(
        ".section .text.start, \"ax\"",
        ".globl _start",
        "_start:",
        "la sp, _stack_top",
        ".option push",
        ".option arch, +zicsr",
        "li t0, 0x2000",
        "csrs mstatus, t0",
        "la t0, 1f",
        "csrw mtvec, t0",
        ".option pop",
        "call reset",
        ".balign 4",
        "1: j fault",
    );

    #[unsafe(no_mangle)]
    extern "C" fn reset() -> ! {
        super::run()
    }
}

// The startup of the Espressif toolchain calls `main`, and its library has the semihosting.
#[cfg(target_arch = "xtensa")]
mod startup {
    mod library {
        unsafe extern "C" {
            pub fn write(file: i32, buffer: *const u8, length: usize) -> isize;
            pub safe fn exit(code: i32) -> !;
        }
    }

    pub use library::exit;

    pub fn write(text: &[u8]) {
        // SAFETY: The buffer is valid for its length. 1 is the standard output.
        unsafe { library::write(1, text.as_ptr(), text.len()) };
    }

    #[unsafe(no_mangle)]
    extern "C" fn main() -> i32 {
        // SAFETY: This sets only the register `ATOMCTL`, which permits the instruction `s32c1i`
        // on the RAM. The boot ROM of a chip does this, and the startup of the simulator does not.
        unsafe { core::arch::asm!("movi a8, 0x15", "wsr.atomctl a8", "rsync", out("a8") _) };
        super::run()
    }
}

#[cfg(target_arch = "xtensa")]
pub use startup::{exit, write};
