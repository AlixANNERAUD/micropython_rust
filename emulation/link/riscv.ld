/* The RAM of the machine `virt`. The emulator starts at its first address and loads each section
   at its address, so the startup copies no data. */
MEMORY
{
  RAM (rwx) : ORIGIN = 0x80000000, LENGTH = 8M
}
_stack_top = ORIGIN(RAM) + LENGTH(RAM);
ENTRY(_start)
SECTIONS
{
  .text : { KEEP(*(.text.start)) *(.text .text.*) } > RAM
  .rodata : { *(.rodata .rodata.* .srodata .srodata.*) } > RAM
  .data : { *(.data .data.* .sdata .sdata.*) } > RAM
  .bss : { *(.bss .bss.* .sbss .sbss.*) *(COMMON) } > RAM
}
