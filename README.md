# rv32-emu

[![CI](https://github.com/Charon6000/rv32-emu/actions/workflows/ci.yml/badge.svg)](https://github.com/Charon6000/rv32-emu/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

A small, readable **RISC-V RV32I emulator** written in Rust, with bare-metal firmware written in C.

```console
$ make -C firmware
$ cargo run --release -- run firmware/build/hello.elf
Hello from RISC-V!
```

> **Status: work in progress.** C programs compiled for RV32I load from ELF files and run on the emulator, printing through a memory-mapped UART. Next: the official `riscv-tests` compliance suite and an execution trace. See the [roadmap](#roadmap).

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
rvemu run <ELF> [--max-steps N] [--ram-mib M]
```

| Option        | Meaning                                              | Default |
|---------------|------------------------------------------------------|---------|
| `--max-steps` | stop after N instructions (guards against infinite loops) | none |
| `--ram-mib`   | amount of RAM in MiB                                 | 16      |

The exit status of `rvemu` is the exit code of the emulated program (low 8 bits). Emulator-level conditions use these statuses:

| Status | Meaning                                              |
|--------|------------------------------------------------------|
| 1      | emulator error: unreadable or invalid ELF, illegal instruction, unmapped access, ... |
| 2      | invalid command line                                 |
| 124    | `--max-steps` reached (same as coreutils `timeout`)  |
| 133    | the program executed `ebreak` (128 + SIGTRAP)        |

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

## Architecture

```mermaid
flowchart LR
    CLI[rvemu CLI] --> Loader[elf]
    CLI --> Run[run]
    Loader -->|segments| Bus
    Run --> CPU[cpu]
    CPU -->|fetch / load / store| Bus[bus]
    CPU --> Decoder[decode]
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
| `error`   | shared error type                                        |
| `main.rs` | the `rvemu` command line (`clap`), a thin wrapper around the above |

## Design decisions

- **Decode once, execute on a typed enum.** `decode()` turns a word into an `Instruction` with every immediate already sign-extended, so the CPU never touches raw bit fields. Reserved encodings and unsupported extensions (M, A, C, Zicsr) are rejected as illegal instructions instead of being silently ignored.
- **The CPU depends on a `Memory` trait, not on a concrete bus.** `Cpu::step` is generic over `Memory`, which is why the CPU was testable before any RAM or UART existed, and why the real bus plugs in without touching it.
- **Devices know offsets, not addresses.** A `Device` only sees offsets from its own base and the `Bus` decides where it lives, so RAM or a UART can be remapped (or instantiated twice) without touching the device. The bus only forwards an access if it fits entirely inside one device, and refuses overlapping or out-of-range mappings when they are made, not when they are first hit.
- **The UART writes to any `Write` sink.** It targets stdout in the CLI and a `SharedBuffer` in tests, so firmware output can be asserted on without capturing the process's stdout.
- **Failed instructions have no side effects.** If a step returns an error (illegal instruction, unmapped address, misaligned jump), the PC and registers are exactly as before the instruction.
- **The loader rejects what it cannot run, with a reason.** An ELF that uses the compressed extension or a hard-float ABI is refused up front with a message naming the compiler flag to change, instead of failing later with an opaque "illegal instruction". Segments are placed at their physical address (`p_paddr`), written through the `Memory` trait, and the part of a segment beyond its file data (`.bss`) is zero-filled.
- **The CPU does not decide what `ecall` means.** `step` just reports `StepEvent::Ecall`; the `run` module gives it a meaning (exit). A different front end could implement other calls without touching the CPU.
- **Errors are values.** The library has no `unwrap()` and no `unsafe` (`unsafe_code = "forbid"`, `clippy::unwrap_used = "deny"` in `Cargo.toml`).
- **Tests are independent of the code under test.** The decoder is checked against words taken from real assembler output, and against a separate test-only encoder written from the spec's format diagrams, so a bug has to be made twice, identically, to go unnoticed. The loader and CLI tests build ELF files byte by byte (including deliberately broken ones), so they need no compiler.

## Behaviour notes

- `ecall` and `ebreak` do not trap; `step` returns `StepEvent::Ecall` / `StepEvent::Ebreak` with the PC already advanced, so the host decides what they mean (`rvemu` stops on both).
- Every instruction must be 4-byte aligned (no compressed extension); a misaligned PC or taken jump/branch target is an error. A branch that is *not* taken never traps.
- Misaligned loads and stores are not trapped by the CPU; whether they work is up to the `Memory` implementation (RAM allows them).
- `fence` is a no-op (single hart, no caches).

## Roadmap

- [x] Project skeleton, CI, license
- [x] Instruction decoder
- [x] CPU core (ALU, loads/stores, branches, jumps)
- [x] Bus, RAM and UART
- [x] ELF loader and CLI
- [x] C firmware (hello world, Fibonacci)
- [ ] `riscv-tests` compliance runner
- [ ] Execution trace (`--trace`) and comparison with [Renode](https://renode.io)

## Development

```sh
cargo fmt --all
cargo clippy --all-targets -- -D warnings
cargo test
cargo doc --no-deps --open
```

Tests come in three layers: unit tests next to the code (decoder, CPU, bus, devices, run loop), integration tests in `tests/` that exercise the ELF loader and the `rvemu` binary on hand-built ELF files, and `tests/firmware.rs`, which runs the compiled C programs. The firmware tests are skipped with a message when `firmware/build/` does not exist; set `REQUIRE_FIRMWARE=1` (as CI does) to make that an error.

CI runs the same checks on every push and pull request, plus a job that builds the firmware and runs it on the emulator.

## License

MIT, see [LICENSE](LICENSE).
