# rv32-emu

[![CI](https://github.com/Charon6000/rv32-emu/actions/workflows/ci.yml/badge.svg)](https://github.com/Charon6000/rv32-emu/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

A small, readable **RISC-V RV32I emulator** written in Rust, with bare-metal firmware written in C.

> **Status: work in progress.** The decoder, CPU core (all of RV32I), bus, RAM and UART are implemented and tested; machine code in RAM can already print through the UART. The ELF loader and CLI are next. See the [roadmap](#roadmap).

## Why

I wanted to understand how a processor really executes code, one layer below the C and assembly I normally write. An emulator forces you to deal with instruction encodings, memory-mapped I/O and a precise specification, and it makes testing firmware possible without physical hardware.

## Goals

- Execute RV32I programs compiled from C and assembly
- Memory-mapped UART so firmware can print to the terminal
- Load ELF executables
- Pass the official `riscv-tests` (rv32ui) suite
- No `unsafe`, no `unwrap()` in library code, clean `clippy`

## Quick start

```sh
git clone https://github.com/Charon6000/rv32-emu
cd rv32-emu
cargo test
cargo run -- --help   # CLI is not implemented yet
```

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

## Architecture

```mermaid
flowchart LR
    ELF[ELF file] --> Loader[elf]
    Loader --> Bus
    CPU[cpu] -->|fetch / load / store| Bus[bus]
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
| `elf`     | loads ELF32 executables                                  |
| `error`   | shared error type                                        |

## Design decisions

- **Decode once, execute on a typed enum.** `decode()` turns a word into an `Instruction` with every immediate already sign-extended, so the CPU never touches raw bit fields. Reserved encodings and unsupported extensions (M, A, C, Zicsr) are rejected as illegal instructions instead of being silently ignored.
- **The CPU depends on a `Memory` trait, not on a concrete bus.** `Cpu::step` is generic over `Memory`, which is why the CPU was testable before any RAM or UART existed, and why the real bus (day 5) will plug in without touching it.
- **Devices know offsets, not addresses.** A `Device` only sees offsets from its own base and the `Bus` decides where it lives, so RAM or a UART can be remapped (or instantiated twice) without touching the device. The bus only forwards an access if it fits entirely inside one device, and refuses overlapping or out-of-range mappings when they are made, not when they are first hit.
- **The UART writes to any `Write` sink.** It targets stdout in the CLI and a `SharedBuffer` in tests, so firmware output can be asserted on without capturing the process's stdout.
- **Failed instructions have no side effects.** If a step returns an error (illegal instruction, unmapped address, misaligned jump), the PC and registers are exactly as before the instruction.
- **Errors are values.** The library has no `unwrap()` and no `unsafe` (`unsafe_code = "forbid"`, `clippy::unwrap_used = "deny"` in `Cargo.toml`).
- **Tests are independent of the code under test.** The decoder is checked against words taken from real assembler output, and against a separate test-only encoder written from the spec's format diagrams, so a bug has to be made twice, identically, to go unnoticed.

## Behaviour notes

- `ecall` and `ebreak` do not trap; `step` returns `StepEvent::Ecall` / `StepEvent::Ebreak` with the PC already advanced, so the host (for example the CLI) decides what they mean.
- Every instruction must be 4-byte aligned (no compressed extension); a misaligned PC or taken jump/branch target is an error. A branch that is *not* taken never traps.
- Misaligned loads and stores are not trapped by the CPU; whether they work is up to the `Memory` implementation.
- `fence` is a no-op (single hart, no caches).

## Roadmap

- [x] Project skeleton, CI, license
- [x] Instruction decoder
- [x] CPU core (ALU, loads/stores, branches, jumps)
- [x] Bus, RAM and UART
- [ ] ELF loader and CLI
- [ ] C firmware (hello world)
- [ ] `riscv-tests` compliance runner
- [ ] Execution trace (`--trace`) and comparison with [Renode](https://renode.io)

## Development

```sh
cargo fmt --all
cargo clippy --all-targets -- -D warnings
cargo test
cargo doc --no-deps --open
```

CI runs the same checks on every push and pull request.

## License

MIT, see [LICENSE](LICENSE).
