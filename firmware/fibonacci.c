/* Prints the first Fibonacci numbers: a loop, additions and a function call
 * into the UART driver, all running on the emulated CPU. */

#include "uart.h"

int main(void)
{
    unsigned int a = 0; /* fib(i)   */
    unsigned int b = 1; /* fib(i+1) */

    for (unsigned int i = 0; i <= 20; i++) {
        uart_puts("fib(");
        uart_put_u32(i);
        uart_puts(") = ");
        uart_put_u32(a);
        uart_putc('\n');

        unsigned int next = a + b;
        a = b;
        b = next;
    }
    return 0;
}
