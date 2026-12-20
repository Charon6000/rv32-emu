// Minimal test environment for running the official riscv-tests rv32ui
// programs on rv32-emu.
//
// The upstream "p" environment (riscv-test-env/p/riscv_test.h) first sets up
// machine mode through CSRs (mtvec, mstatus, pmp*, satp, mepc, mret, ...) and
// reports results through a `tohost` memory location. rv32-emu implements
// neither CSRs nor privilege levels, so this header replaces it with the
// smallest environment that still runs the unmodified test bodies:
//
//   * execution starts at `_start`, directly in RAM;
//   * a test reports its result with the `exit` environment call
//     (a7 = 93, a0 = status), which is also what the upstream PASS/FAIL
//     macros end with.
//
// Result convention (same as upstream): TESTNUM (gp) holds the number of the
// sub-test being run. PASS exits with a0 = 0; FAIL exits with
// a0 = (TESTNUM << 1) | 1, so the failing sub-test can be recovered as a0 >> 1.

#ifndef RVEMU_RISCV_TEST_H
#define RVEMU_RISCV_TEST_H

// The rv32ui sources do `#undef RVTEST_RV64U / #define RVTEST_RV64U RVTEST_RV32U`
// to share the rv64ui test bodies. Nothing needs to be configured here.
#define RVTEST_RV32U
#define RVTEST_RV64U

#define TESTNUM gp

#define RVTEST_CODE_BEGIN                                                      \
        .section .text.init;                                                   \
        .align  6;                                                             \
        .globl _start;                                                         \
_start:

// Never executed (PASS/FAIL leave through ecall); an illegal instruction
// makes a runaway program stop loudly instead of falling into the data.
#define RVTEST_CODE_END                                                        \
        unimp

#define RVTEST_PASS                                                            \
        fence;                                                                 \
        li      TESTNUM, 1;                                                    \
        li      a7, 93;                                                        \
        li      a0, 0;                                                         \
        ecall

#define RVTEST_FAIL                                                            \
        fence;                                                                 \
1:      beqz    TESTNUM, 1b;                                                   \
        sll     TESTNUM, TESTNUM, 1;                                           \
        or      TESTNUM, TESTNUM, 1;                                           \
        li      a7, 93;                                                        \
        addi    a0, TESTNUM, 0;                                                \
        ecall

#define RVTEST_DATA_BEGIN                                                      \
        .align  4;                                                             \
        .global begin_signature;                                               \
begin_signature:

#define RVTEST_DATA_END                                                        \
        .align  4;                                                             \
        .global end_signature;                                                 \
end_signature:

#endif // RVEMU_RISCV_TEST_H
