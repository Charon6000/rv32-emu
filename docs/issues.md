# Planned issues and milestones

Create these on GitHub (Issues tab) to show the plan. One milestone per bullet group.

## Milestone: v0.1.0 (MVP)

- [ ] **Decoder**: enum `Instruction`, decode R/I/S/B/U/J formats, unit tests
- [ ] **CPU core**: registers, ALU ops, shifts, tests per instruction group
- [ ] **Loads/stores**: correct sizes and sign extension
- [ ] **Branches and jumps**: BEQ..BGEU, JAL, JALR, LUI, AUIPC
- [ ] **Bus**: `Device` trait, address map, error handling
- [ ] **Devices**: RAM and UART (stdout)
- [ ] **ELF loader** and CLI (`rvemu run firmware.elf`)
- [ ] **C firmware**: `crt0.S`, linker script, hello world
- [ ] **Compliance**: run `riscv-tests` rv32ui, document results in README
- [ ] **ECALL** exit and `--max-steps`
- [ ] **Docs**: README polish, doc comments, architecture diagram
- [ ] **Release** v0.1.0

## Milestone: v0.2.0 (stretch)

- [ ] `--trace` execution log
- [ ] Compare traces with Renode on the same ELF
- [ ] M extension (mul/div)
- [ ] Timer and interrupts
