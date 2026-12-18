# Start-up code: the first thing the CPU executes.
#
# A C program cannot run on bare metal until three things are true: the stack
# pointer is valid, .bss is zeroed, and somebody calls main(). There is no
# operating system to do it, so this file does it.

    .section .text.init
    .globl  _start
_start:
    # 1. Stack grows down from the top of RAM (symbol from link.ld).
    la      sp, _stack_top

    # 2. C guarantees that uninitialised globals start as zero.
    la      t0, _bss_start
    la      t1, _bss_end
1:  bgeu    t0, t1, 2f
    sw      zero, 0(t0)
    addi    t0, t0, 4
    j       1b
2:
    # 3. Run the program. main() returns its exit code in a0.
    call    main

    # 4. exit(a0): environment call 93, same convention as the RISC-V Linux ABI.
    li      a7, 93
    ecall

    # Not reached: the emulator stops at the ecall above.
3:  j       3b
