# Changelog

## 0.1.0

First release.

### Emulator
- RV32I decoder and CPU core, plus `fence.i` (Zifencei) as a no-op.
- Bus with RAM (`0x8000_0000`, 16 MiB by default) and a memory-mapped UART (`0x1000_0000`).
- ELF32 loader that rejects what it cannot run (wrong class, endianness or machine, compressed or hard-float flags) with a clear message.
- `exit` environment call (`a7 = 93`), `--max-steps`, distinct exit statuses for emulator errors.

### Debugging
- `--trace`: one line per executed instruction on stderr (PC, word, disassembly, register write, memory access, taken jump).
- Disassembler checked against `llvm-objdump -M no-aliases` on more than 10,000 instructions.
- `tools/tracediff.py` compares a trace with a Renode execution trace; run on `rv32ui-add`, the first 424 instructions are identical (Renode does not record the final block that ends in `ecall`).

### Testing
- Official `riscv-tests` rv32ui: 43 of 43 pass; the suite was checked with 11 injected CPU bugs (9 caught, the other two explained in the README).
- 115 tests in total; CI builds the C firmware, runs the compliance suite and the disassembler cross-check.

### Known limitations
See the Limitations section of the README.
