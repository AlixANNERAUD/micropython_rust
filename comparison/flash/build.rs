//! Gives the linker the memory of the emulated machine of `emulation/`.

fn main() {
    let directory = std::env::var("CARGO_MANIFEST_DIR").expect("set by Cargo");
    println!("cargo::rustc-link-arg-bins=-T{directory}/../../emulation/link/arm.ld");
}
