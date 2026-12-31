# How to update MicroPython

This task is for a contributor to this repository. It moves the submodule to another release of MicroPython. It needs
the network, [mise](https://mise.jdx.dev), Python 3 and [uv](https://docs.astral.sh/uv/).

1. Move the submodule, and record the release in the version of the crates:

   ```sh
   tools/update-micropython.sh v1.29.0
   ```

   Give the tag of the new release.
2. Compare `crates/micropython-sys/interface/mpconfigport.h` with the release notes. A new option of MicroPython can
   add code or change the behaviour of scripts.
3. Compare the file list in `crates/micropython-sys/Cargo.toml` with the files of `py/`. If a new file of `py/`
   includes `scope.h` or `emit.h` and reads their structures, add it to the files of `wide_counts.h` in
   `crates/micropython-sys/build.rs`.
4. Check the submodule and the generated tables:

   ```sh
   mise run check-micropython
   mise run compare-tables
   ```

   `check-micropython` also fails if a file changed that the garbage collector for WebAssembly depends on. Then
   compare each condition at the start of `crates/micropython-sys/interface/webassembly.c` with the new files, run
   `mise run test-access`, and write the new hashes in `tools/update-micropython.sh`.

   It has similar checks for the loader of bytecode and for the opcodes of the virtual machine. Each message says what
   you must read.

5. Write the version of `mpy-cross` for the release in `tools/compile-bytecode.sh`, and in
   [how to run bytecode](../how-to/run-bytecode.md). Then compile the test files again:

   ```sh
   tools/compile-bytecode.sh
   ```

6. Run the checks:

   ```sh
   mise run check
   mise run test-sanitizers
   mise run test-emulated
   mise run test-webassembly
   ```

7. Search the code for `UPSTREAM`. For each mark, read its issue. If the new release corrects the fault, remove the
   workaround.
8. Search the documentation for the old release number, and correct it.
9. Check the pages [language](../reference/language.md) and [limits](../reference/limits.md) again.

Before a publication, increase the version number of `micropython-sys`: crates.io ignores the text after the plus
sign, which names the release of MicroPython.
