/* Minimal UART driver for the emulator's memory-mapped serial port.
 *
 * Register map (see the README):
 *   0x10000000  TX      write a byte to print it
 *   0x10000004  STATUS  bit 0 = transmitter ready
 *
 * The registers are `volatile`: every access must really reach the device,
 * and the compiler must neither merge nor reorder them.
 *
 * RV32I has no multiply or divide instructions, and there is no libgcc here,
 * so nothing in this file may use `*`, `/` or `%` on variables. That is why
 * uart_put_u32() subtracts powers of ten instead of dividing by ten.
 */

#ifndef UART_H
#define UART_H

#define UART_TX     (*(volatile unsigned char *)0x10000000u)
#define UART_STATUS (*(volatile unsigned int *)0x10000004u)
#define UART_TX_READY 1u

static inline void uart_putc(char c)
{
    while (!(UART_STATUS & UART_TX_READY)) {
        /* wait until the transmitter can take a byte */
    }
    UART_TX = (unsigned char)c;
}

static inline void uart_puts(const char *s)
{
    while (*s) {
        uart_putc(*s++);
    }
}

/* Prints an unsigned number in decimal, without leading zeros. */
static inline void uart_put_u32(unsigned int n)
{
    static const unsigned int powers[] = {
        1000000000u, 100000000u, 10000000u, 1000000u, 100000u,
        10000u,      1000u,      100u,      10u,      1u,
    };
    int started = 0;

    for (int i = 0; i < 10; i++) {
        unsigned int digit = 0;
        while (n >= powers[i]) {
            n -= powers[i];
            digit++;
        }
        /* Skip leading zeros, but always print the last digit. */
        if (digit != 0 || started || i == 9) {
            uart_putc((char)('0' + digit));
            started = 1;
        }
    }
}

/* Prints a number as 0x followed by exactly eight hex digits. */
static inline void uart_put_hex(unsigned int n)
{
    uart_puts("0x");
    for (int shift = 28; shift >= 0; shift -= 4) {
        unsigned int nibble = (n >> shift) & 0xfu;
        uart_putc((char)(nibble < 10 ? '0' + nibble : 'a' + (nibble - 10)));
    }
}

#endif /* UART_H */
