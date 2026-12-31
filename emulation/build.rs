//! Gives the linker the memory of the emulated machine.

use std::env;

fn main() {
    println!("cargo::rerun-if-changed=link");
    let manifest = env::var("CARGO_MANIFEST_DIR").expect("set by Cargo");
    let architecture = env::var("CARGO_CFG_TARGET_ARCH").expect("set by Cargo");
    let arguments = match architecture.as_str() {
        "arm" => vec![format!("-T{manifest}/link/arm.ld")],
        "riscv32" => vec![format!("-T{manifest}/link/riscv.ld")],
        // The Espressif GCC links. It has the startup code, the memory maps and the semihosting
        // of QEMU. Rust gives `-nodefaultlibs`, so the libraries are here.
        "xtensa" => [
            "-specs=sim.elf.specs",
            "-specs=sys.qemu.specs",
            "-Wl,--defsym=entire_dram_seg=1",
            "-Tmemory.elf.ld",
            &format!("-T{manifest}/link/xtensa.ld"),
            "-Tapp.elf.ld",
            "-Wl,--start-group,-lc,-lgloss,--whole-archive,-lsys_qemu,--no-whole-archive,-lpthread_stubs,-lgcc,--end-group",
        ]
        .map(String::from)
        .to_vec(),
        other => panic!("no emulated machine for {other}"),
    };
    for argument in arguments {
        println!("cargo::rustc-link-arg-bins={argument}");
    }
}
