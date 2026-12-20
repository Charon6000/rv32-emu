# rv32-emu

[![CI](https://github.com/Charon6000/rv32-emu/actions/workflows/ci.yml/badge.svg)](https://github.com/Charon6000/rv32-emu/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

A small, readable **RISC-V RV32I emulator** written in Rust, with bare-metal firmware written in C.

```console
$ make -C firmware
$ cargo run --release -- run firmware/build/hello.elf
Hello from RISC-V!
```

> **Status: v0.1.0.** C programs compiled for RV32I load from ELF files and run on the emulator, printing through a memory-mapped UART. All 43 programs of the official `riscv-tests` rv32ui suite pass ([details](#compliance)), and `--trace` output was compared with [Renode](https://renode.io) on the same ELF ([details](docs/renode.md)). Not implemented: M/A/C extensions, CSRs, privilege levels and interrupts (see the [roadmap](#roadmap)).

## At a glance

| | |
|---|---|
| Instruction set | RV32I + `fence.i` (Zifencei), 4-byte instructions only |
| Compliance | 43 / 43 official `riscv-tests` rv32ui programs |
| Tests | 115 (unit, CLI, ELF loader, firmware, compliance, disassembler cross-check) |
| Code | about 3,000 lines of Rust in `src/` (unit tests included), no `unsafe`, no `unwrap()`, `clippy -D warnings` clean |
| Dependencies | `clap`, `object` (ELF parsing), `thiserror` |
| Debugging | `--trace`: PC, instruction word, disassembly, register and memory effects |

## Why

I wanted to understand how a processor really executes code, one layer below the C and assembly I normally write. An emulator forces you to deal with instruction encodings, memory-mapped I/O and a precise specification, and it makes testing firmware possible without physical hardware.

## Goals

- Execute RV32I programs compiled from C and assembly
- Memory-mapped UART so firmware can print to the terminal
- Load ELF executables
- Pass the official `riscv-tests` (rv32ui) suite
- No `unsafe`, no `unwrap()` in library code, clean `clippy`

## Quick start

You need a Rust toolchain. To build the example firmware you also need a RISC-V compiler: either `clang` + `lld` (`sudo apt install clang lld llvm`), or a GNU toolchain such as `gcc-riscv64-unknown-elf`.

```sh
git clone https://github.com/Charon6000/rv32-emu
cd rv32-emu
cargo test                                   # unit and integration tests

make -C firmware                             # compile the C examples to RV32I ELF files
cargo run --release -- run firmware/build/hello.elf
cargo run --release -- run firmware/build/fibonacci.elf
```

## Usage

```text
rvemu run <ELF> [--max-steps N] [--ram-mib M] [--trace]
```

| Option        | Meaning                                              | Default |
|---------------|------------------------------------------------------|---------|
| `--max-steps` | stop after N instructions (guards against infinite loops) | none |
| `--ram-mib`   | amount of RAM in MiB                                 | 16      |
| `--trace`     | print every executed instruction to stderr (see [Tracing](#tracing)) | off |

The exit status of `rvemu` is the exit code of the emulated program (low 8 bits). Emulator-level conditions use these statuses:

| Status | Meaning                                              |
|--------|------------------------------------------------------|
| 1      | emulator error: unreadable or invalid ELF, illegal instruction, unmapped access, ... |
| 2      | invalid command line                                 |
| 124    | `--max-steps` reached (same as coreutils `timeout`)  |
| 133    | the program executed `ebreak` (128 + SIGTRAP)        |

### Tracing

`rvemu run --trace prog.elf` prints one line per executed instruction to **stderr** (stdout stays the program's UART output, so the two can be redirected separately):

```text
80000000  100005b7  lui a1, 0x10000               a1=0x10000000
80000004  04100613  addi a2, zero, 65             a2=0x00000041
80000008  00c58023  sb a2, 0(a1)                  [0x10000000] <- 0x41
8000000c  05d00893  addi a7, zero, 93             a7=0x0000005d
80000010  00000513  addi a0, zero, 0              a0=0x00000000
80000014  00000073  ecall
```

Columns: PC, raw word, disassembly (objdump `no-aliases` style), effects. Effects are `reg=value` for a register write (never for `x0`), `reg=value <- [addr]` for a load, `[addr] <- value` for a store (truncated to the access width) and `-> target` when the next PC is not `pc + 4`. Branch and `jal` offsets are relative decimals.

The disassembler is checked against `llvm-objdump -M no-aliases` on every instruction of the firmware and rv32ui ELFs (`tests/disasm_crosscheck.rs`). Comparing the trace with Renode is described in [docs/renode.md](docs/renode.md).

### Environment calls

There is no operating system, but a program needs a way to stop. `ecall` implements one call, with the RISC-V Linux register convention:

| Register | Meaning                  |
|----------|--------------------------|
| `a7`     | call number, `93` = exit |
| `a0`     | exit code                |

Any other call number is reported as an error rather than silently ignored.

## Memory map

| Region | Base address  | Size   | Notes                  |
|--------|---------------|--------|------------------------|
| UART   | `0x1000_0000` | 8 B    | see registers below    |
| RAM    | `0x8000_0000` | 16 MiB | program is loaded here |

Any access outside these regions fails with an `Unmapped` error carrying the faulting address.

### UART registers

| Offset | Name     | Access | Meaning                                   |
|--------|----------|--------|-------------------------------------------|
| `0x0`  | `TX`     | write  | the low byte is printed to the output     |
| `0x4`  | `STATUS` | read   | bit 0 = transmitter ready (always 1 here) |

Firmware prints a character with a single byte store, for example in C:

```c
#define UART_TX (*(volatile unsigned char *)0x10000000)
UART_TX = 'A';
```

## Firmware

`firmware/` holds the bare-metal C examples and everything needed to run C without an operating system:

| File          | Role                                                                          |
|---------------|-------------------------------------------------------------------------------|
| `crt0.S`      | start-up code: sets the stack pointer, zeroes `.bss`, calls `main`, then calls `exit(main())` |
| `link.ld`     | linker script: puts code, data, `.bss` and the stack into RAM at `0x8000_0000` |
| `uart.h`      | tiny UART driver (`uart_putc`, `uart_puts`, `uart_put_u32`, `uart_put_hex`)    |
| `hello.c`     | prints a greeting                                                             |
| `fibonacci.c` | prints `fib(0)` to `fib(20)`                                                  |
| `exitcode.c`  | `return 42;`, to show that `main`'s value becomes the exit status             |

Programs are built with `-march=rv32i -mabi=ilp32 -ffreestanding -nostdlib`. RV32I has no multiply or divide instruction and there is no runtime library, so the firmware avoids `*`, `/` and `%` on variables (`uart_put_u32` subtracts powers of ten instead of dividing). The Makefile picks a GNU RISC-V toolchain if one is installed and otherwise falls back to `clang` + `lld`; CI builds the firmware with clang and runs it on the emulator. `make -C firmware disasm` shows the generated machine code.

## Compliance

The emulator runs the official [riscv-tests](https://github.com/riscv-software-src/riscv-tests) `rv32ui` suite (user-level integer instructions). **All 43 programs pass**, each in between 5 and 927 instructions.

```sh
bash compliance/build.sh                          # fetches a pinned riscv-tests commit, builds the ELF files
cargo test --test riscv_tests -- --nocapture      # runs them and prints a per-test table
```

| Group            | Tests                                    | Result |
|------------------|------------------------------------------|--------|
| Arithmetic       | `add` `addi` `sub`                       | 3/3    |
| Logic            | `and` `andi` `or` `ori` `xor` `xori`     | 6/6    |
| Shifts           | `sll` `slli` `srl` `srli` `sra` `srai`   | 6/6    |
| Comparison       | `slt` `slti` `sltu` `sltiu`              | 4/4    |
| Upper immediates | `lui` `auipc`                            | 2/2    |
| Branches         | `beq` `bne` `blt` `bge` `bltu` `bgeu`    | 6/6    |
| Jumps            | `jal` `jalr`                             | 2/2    |
| Loads            | `lb` `lbu` `lh` `lhu` `lw`               | 5/5    |
| Stores           | `sb` `sh` `sw`                           | 3/3    |
| Memory patterns  | `ld_st` `st_ld` `ma_data`                | 3/3    |
| Fences and misc  | `fence` `fence_i` `simple`               | 3/3    |

How it is set up, and what it does not cover:

- **Unmodified test bodies, custom environment.** The instructions, operands and expected values come straight from upstream. Only the program start and end differ: upstream's `p` environment configures machine mode through CSRs and traps, which this emulator does not implement, so `compliance/env/riscv_test.h` replaces it with a minimal one. Results are reported with the same `exit` environment call the upstream `PASS`/`FAIL` macros end with: `a0 = 0` is a pass, otherwise `a0 = (sub-test << 1) | 1` points at the failing `TEST_CASE`.
- **`fence_i`** passes because `fence.i` is a no-op here. There is no instruction cache (every fetch reads memory), so freshly written code is simply what runs next. A unit test shows this with self-modifying code.
- **`ma_data`** passes because misaligned loads and stores work directly instead of trapping, which the specification permits.
- **Not covered:** the M, A and C extensions, CSRs and the privileged tests (`rv32mi`, `rv32si`), none of which the emulator implements.
- **Reproducible:** `compliance/build.sh` fetches a pinned `riscv-tests` revision. CI runs the whole thing on every push and fails if fewer than 40 tests were found, so it cannot pass by running nothing.

**Does the suite actually catch bugs?** A green table proves little unless failing is possible, so I injected 11 deliberate bugs into the CPU, one at a time (for example `sra` shifting logically, `bltu` comparing signed, `lb` without sign extension, `auipc` forgetting the PC). The suite caught 9, always in the expected tests and with the right sub-test number. Of the two survivors, one (`jalr` not clearing bit 0 of its target) is covered by a unit test instead, because the official test never jumps to an odd address; the other (`x0` writable) is an equivalent mutant, since reads of `x0` are guarded too, and removing both guards is caught by 21 compliance tests.

## Architecture

```mermaid
flowchart LR
    CLI[rvemu CLI] --> Loader[elf]
    CLI --> Run[run]
    Loader -->|segments| Bus
    Run --> CPU[cpu]
    CPU -->|fetch / load / store| Bus[bus]
    CPU --> Decoder[decode]
    Run -.->|trace flag| Trace[trace]
    Trace --> CPU
    Bus --> RAM[devices::Ram]
    Bus --> UART[devices::Uart]
```

| Module    | Responsibility                                           |
|-----------|----------------------------------------------------------|
| `decode`  | instruction word to `Instruction` (R/I/S/B/U/J formats)  |
| `cpu`     | registers, program counter, instruction execution        |
| `bus`     | `Memory` (CPU side), `Device` (peripheral side), `Bus` address map |
| `devices` | RAM, UART                                                |
| `elf`     | validates ELF32 RISC-V executables and loads their segments |
| `run`     | step loop, `exit` environment call, instruction limit    |
| `trace`   | `step_traced`: per-instruction record (register write, memory access, jump) and its text form |
| `error`   | shared error type                                        |
| `main.rs` | the `rvemu` command line (`clap`), a thin wrapper around the above |

## Design decisions

- **Decode once, execute on a typed enum.** `decode()` turns a word into an `Instruction` with every immediate already sign-extended, so the CPU never touches raw bit fields. Reserved encodings and unsupported extensions (M, A, C, Zicsr) are rejected as illegal instructions instead of being silently ignored.
- **The CPU depends on a `Memory` trait, not on a concrete bus.** `Cpu::step` is generic over `Memory`, which is why the CPU was testable before any RAM or UART existed, and why the real bus plugs in without touching it.
- **Devices know offsets, not addresses.** A `Device` only sees offsets from its own base and the `Bus` decides where it lives, so RAM or a UART can be remapped (or instantiated twice) without touching the device. The bus only forwards an access if it fits entirely inside one device, and refuses overlapping or out-of-range mappings when they are made, not when they are first hit.
- **The UART writes to any `Write` sink.** It targets stdout in the CLI and a `SharedBuffer` in tests, so firmware output can be asserted on without capturing the process's stdout.
- **Failed instructions have no side effects.** If a step returns an error (illegal instruction, unmapped address, misaligned jump), the PC and registers are exactly as before the instruction.
- **The loader rejects what it cannot run, with a reason.** An ELF that uses the compressed extension or a hard-float ABI is refused up front with a message naming the compiler flag to change, instead of failing later with an opaque "illegal instruction". Segments are placed at their physical address (`p_paddr`), written through the `Memory` trait, and the part of a segment beyond its file data (`.bss`) is zero-filled.
- **The compliance suite drove a design decision.** The first run passed 42 of 43 tests; the failure was `fence_i`, which uses `fence.i` (Zifencei). Since there is no instruction cache, `fence.i` is accepted as a no-op instead of being rejected as illegal. The spec also says reserved fields in the fence encodings must be ignored, and the same test checks it, so the decoder ignores `rd`, `rs1` and `imm` of both fences.
- **The CPU does not decide what `ecall` means.** `step` just reports `StepEvent::Ecall`; the `run` module gives it a meaning (exit). A different front end could implement other calls without touching the CPU.
- **Errors are values.** The library has no `unwrap()` and no `unsafe` (`unsafe_code = "forbid"`, `clippy::unwrap_used = "deny"` in `Cargo.toml`).
- **Tests are independent of the code under test.** The decoder is checked against words taken from real assembler output, and against a separate test-only encoder written from the spec's format diagrams, so a bug has to be made twice, identically, to go unnoticed. The loader and CLI tests build ELF files byte by byte (including deliberately broken ones), so they need no compiler.

## Behaviour notes

- `ecall` and `ebreak` do not trap; `step` returns `StepEvent::Ecall` / `StepEvent::Ebreak` with the PC already advanced, so the host decides what they mean (`rvemu` stops on both).
- Every instruction must be 4-byte aligned (no compressed extension); a misaligned PC or taken jump/branch target is an error. A branch that is *not* taken never traps.
- Misaligned loads and stores are not trapped by the CPU; whether they work is up to the `Memory` implementation (RAM allows them).
- `fence` and `fence.i` are no-ops (single hart, no caches, instruction fetches always read memory).

## Roadmap

- [x] Project skeleton, CI, license
- [x] Instruction decoder
- [x] CPU core (ALU, loads/stores, branches, jumps)
- [x] Bus, RAM and UART
- [x] ELF loader and CLI
- [x] C firmware (hello world, Fibonacci)
- [x] `riscv-tests` compliance runner (rv32ui: 43/43)
- [x] Execution trace (`--trace`), disassembler checked against `llvm-objdump`
- [x] Trace compared with real [Renode](https://renode.io) on `rv32ui-add` (424 recorded instructions identical; see [docs/renode.md](docs/renode.md))
- [x] v0.1.0 release

Ideas for later: compare traces for more programs, M extension (multiply and divide), CSRs with machine-mode traps, a timer and interrupts, a GDB stub.

## Development

```sh
cargo fmt --all
cargo clippy --all-targets -- -D warnings
cargo test
cargo doc --no-deps --open
```

Tests come in five layers: unit tests next to the code (decoder, CPU, bus, devices, run loop, trace), integration tests in `tests/` that exercise the ELF loader and the `rvemu` binary on hand-built ELF files, `tests/firmware.rs`, which runs the compiled C programs, `tests/riscv_tests.rs`, which runs the official [compliance suite](#compliance), and `tests/disasm_crosscheck.rs`, which compares the disassembler with `llvm-objdump`. The last three are skipped with a message when their inputs are missing (`make -C firmware`, `bash compliance/build.sh`, `llvm-objdump`); set `REQUIRE_FIRMWARE=1` / `REQUIRE_RISCV_TESTS=1` / `REQUIRE_OBJDUMP=1` (as CI does) to make that an error.

CI runs the same checks on every push and pull request, plus one job that builds the firmware and runs it on the emulator, and one that runs the compliance suite and the disassembler cross-check. `tools/test_tracediff.py` tests the trace comparison script.

## Limitations

- RV32I only: no `mul`/`div`, atomics, compressed instructions or floating point. Programs built with those extensions are rejected with a clear message or fail as illegal instructions.
- No CSRs, privilege levels, traps or interrupts. `ecall` and `ebreak` stop the run instead of trapping.
- One hart, flat memory, no caches, no timing model.
- The Renode comparison covers the instruction stream, not register values (Renode's trace has none), and only the programs listed in [docs/renode.md](docs/renode.md).

## License

MIT, see [LICENSE](LICENSE).
