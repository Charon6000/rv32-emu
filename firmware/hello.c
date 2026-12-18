/* The classic first program: print a greeting through the UART. */

#include "uart.h"

int main(void)
{
    uart_puts("Hello from RISC-V!\n");
    return 0;
}
