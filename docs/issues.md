# Planned issues and milestones

Create these on GitHub (Issues tab) to show the plan. One milestone per bullet group.

## Milestone: v0.1.0 (MVP)

- [x] **Decoder**: enum `Instruction`, decode R/I/S/B/U/J formats, unit tests
- [x] **CPU core**: registers, ALU ops, shifts, tests per instruction group
- [x] **Loads/stores**: correct sizes and sign extension
- [x] **Branches and jumps**: BEQ..BGEU, JAL, JALR, LUI, AUIPC
- [x] **Bus**: `Device` trait, address map, error handling
- [x] **Devices**: RAM and UART (stdout)
- [x] **ELF loader** and CLI (`rvemu run firmware.elf`)
- [x] **C firmware**: `crt0.S`, linker script, hello world
- [x] **Compliance**: run `riscv-tests` rv32ui, document results in README
- [x] **ECALL** exit and `--max-steps`
- [x] **Docs**: README polish, doc comments, architecture diagram
- [ ] **Release** v0.1.0

## Milestone: v0.2.0 (stretch)

- [x] `--trace` execution log
- [x] Compare traces with Renode on the same ELF (one program so far, see `docs/renode.md`)
- [ ] M extension (mul/div)
- [ ] Timer and interrupts
