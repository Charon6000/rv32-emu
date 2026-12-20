/* Linker script for the riscv-tests programs: everything in RAM at
 * 0x8000_0000, with `_start` (section .text.init) first. */

OUTPUT_ARCH(riscv)
ENTRY(_start)

MEMORY
{
    RAM (rwx) : ORIGIN = 0x80000000, LENGTH = 1M
}

SECTIONS
{
    .text   : { *(.text.init) *(.text .text.*) } > RAM
    .rodata : { *(.rodata .rodata.*) }           > RAM
    .data   : { *(.data .data.* .sdata .sdata.*) } > RAM
    .bss    : { *(.bss .bss.* .sbss .sbss.* COMMON) } > RAM

    /DISCARD/ : { *(.comment) *(.eh_frame*) }
}
