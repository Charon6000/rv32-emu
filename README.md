# rv32-emu

[![CI](https://github.com/Charon6000/rv32-emu/actions/workflows/ci.yml/badge.svg)](https://github.com/Charon6000/rv32-emu/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

A small, readable **RISC-V RV32I emulator** written in Rust, with bare-metal firmware written in C.

> **Status: work in progress.** The project skeleton and CI are in place; the instruction set is being implemented. See the [roadmap](#roadmap).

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

## Planned memory map

| Region | Base address  | Notes                  |
|--------|---------------|------------------------|
| UART   | `0x1000_0000` | write a byte to print  |
| RAM    | `0x8000_0000` | program is loaded here |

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
| `bus`     | routes accesses to devices by address                    |
| `devices` | RAM, UART                                                |
| `elf`     | loads ELF32 executables                                  |
| `error`   | shared error type                                        |

## Roadmap

- [x] Project skeleton, CI, license
- [ ] Instruction decoder
- [ ] CPU core (ALU, loads/stores, branches, jumps)
- [ ] Bus, RAM and UART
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
