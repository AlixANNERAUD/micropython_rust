/*
 * An addition to `app.elf.ld` of the Espressif GCC.
 *
 * The handler of the `alloca` exception jumps to the window vectors with `j`, which reaches 128 KB.
 * `app.elf.ld` puts the handler after the code of the program, too far away. This puts it before.
 */
SECTIONS
{
  .alloca_exception : { *sim-vectors.o(.literal .text) } > iram_seg
}
INSERT AFTER .vectors;
