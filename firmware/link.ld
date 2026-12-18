/* Linker script: where each part of the program lives in memory.
 *
 * The emulator maps RAM at 0x8000_0000 and starts executing at the ELF entry
 * point, so everything (code, constants, data, stack) goes into RAM. 1 MiB is
 * plenty for these examples; the emulator's default RAM is 16 MiB.
 */

OUTPUT_ARCH(riscv)
ENTRY(_start)

MEMORY
{
    RAM (rwx) : ORIGIN = 0x80000000, LENGTH = 1M
}

SECTIONS
{
    /* Code. crt0's _start must come first. */
    .text :
    {
        *(.text.init)
        *(.text .text.*)
    } > RAM

    /* Read-only data: string literals, const tables. */
    .rodata :
    {
        *(.rodata .rodata.* .srodata .srodata.*)
    } > RAM

    /* Initialised globals: their initial values are stored in the file. */
    .data :
    {
        *(.data .data.* .sdata .sdata.*)
    } > RAM

    /* Zero-initialised globals: no bytes in the file, crt0 clears them. */
    .bss :
    {
        . = ALIGN(4);
        _bss_start = .;
        *(.bss .bss.* .sbss .sbss.* COMMON)
        . = ALIGN(4);
        _bss_end = .;
    } > RAM

    /* The stack starts at the very top of RAM and grows downwards. */
    _stack_top = ORIGIN(RAM) + LENGTH(RAM);

    /DISCARD/ :
    {
        *(.comment)
        *(.eh_frame*)
    }
}
