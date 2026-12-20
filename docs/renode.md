# Comparing a trace with Renode

`rvemu --trace` and [Renode](https://renode.io) should execute the same
instructions in the same order for a given ELF. `tools/tracediff.py` compares
the two sequences of `(pc, instruction word)` and reports the first divergence.

**Status:** run against Renode on Windows with `rv32ui-add.elf`: the first 424
instructions (every PC and every instruction word, including all loop
iterations and taken branches) are identical. Renode's tracer does not record
the final block (`fence`, three `addi`, `ecall`, 5 instructions); that block ends
in a trap, and the trap handler loop that Renode then runs (tens of thousands
of illegal instructions at `0x1010`) is not recorded either, so it looks like
Renode does not record blocks that end in an exception. This is an observation,
not something checked in Renode's source. `tracediff.py --allow-trap-tail`
accepts exactly that case and says how many instructions were not recorded.

## 1. Trace from rvemu

Use a program that does not touch the UART (every `rv32ui-*` test qualifies;
so does `exitcode.elf`), because Renode would need a UART peripheral at
`0x10000000`:

```sh
cargo run --release -- run --trace target/riscv-tests/build/rv32ui-add.elf 2> ours.txt
```

## 2. Trace from Renode

`rv32.repl` (memory map identical to rvemu's RAM):

```text
cpu: CPU.RiscV32 @ sysbus
    cpuType: "rv32i_zifencei"
    timeProvider: empty

ram: Memory.MappedMemory @ sysbus 0x80000000
    size: 0x1000000

trapram: Memory.MappedMemory @ sysbus 0x0
    size: 0x2000
```

(`trapram` lets Renode survive the final `ecall`: the trap vector is at
`0x1010`, which would otherwise abort the machine. It is optional.)

`trace.resc`:

```text
mach create
machine LoadPlatformDescription @rv32.repl
sysbus LoadELF @target/riscv-tests/build/rv32ui-add.elf
sysbus.cpu CreateExecutionTracing "tracer" @renode.txt Disassembly
emulation RunFor "0.01"
quit
```

```sh
renode --console --disable-xwt trace.resc
```

`LoadELF` also sets the PC to the ELF entry point. After the final `ecall`
Renode traps (there is no exit call there) and keeps running; that is fine,
only the instructions rvemu executed are compared.

## 3. Compare

```sh
python3 tools/tracediff.py --allow-trap-tail ours.txt renode.txt
```

Prints `OK: N instructions match` or the first differing instruction with
context (exit status 1).

## What the comparison does not cover

Renode's trace has no register values, so only the instruction stream (and
therefore every branch decision) is compared. Register and memory effects are
covered by the riscv-tests, which check results themselves.
