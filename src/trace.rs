//! Execution tracing: one [`TraceRecord`] per executed instruction.
//!
//! [`step_traced`] behaves exactly like [`Cpu::step`] but also reports what the
//! instruction did: the register it wrote, the memory it touched and where
//! control went. A record prints as one line:
//!
//! ```text
//! 80000000  100005b7  lui a1, 0x10000               a1=0x10000000
//! 80000008  00c58023  sb a2, 0(a1)                  [0x10000000] <- 0x0a
//! 80000014  fe0508e3  beq a0, zero, -16             -> 0x80000004
//! ```
//!
//! Columns: PC, raw instruction word, disassembly, effects. Effects are
//! `reg=value` for a register write (never shown for `x0`), `reg=value <-
//! [addr]` for a load, `[addr] <- value` for a store (value truncated to the
//! access width) and `-> target` when the next PC is not `pc + 4`.

use std::fmt;

use crate::bus::{Memory, Width};
use crate::cpu::{Cpu, StepEvent};
use crate::decode::{Instruction, StoreOp, reg_name};
use crate::error::Result;

/// A register that was written by an instruction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RegWrite {
    /// Register number `1..=31`.
    pub reg: u8,
    /// Value the register holds after the instruction.
    pub value: u32,
}

/// A data memory access made by an instruction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MemAccess {
    /// A load from `addr`.
    Load {
        /// Effective address.
        addr: u32,
    },
    /// A store of `value` (already truncated to `width`) to `addr`.
    Store {
        /// Effective address.
        addr: u32,
        /// Access width.
        width: Width,
        /// Stored value.
        value: u32,
    },
}

/// Everything observable about one executed instruction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TraceRecord {
    /// Address of the instruction.
    pub pc: u32,
    /// Raw instruction word.
    pub word: u32,
    /// Decoded instruction.
    pub instruction: Instruction,
    /// PC after the instruction.
    pub next_pc: u32,
    /// Register written, if any (`x0` writes are not reported).
    pub reg_write: Option<RegWrite>,
    /// Data memory access, if any.
    pub mem_access: Option<MemAccess>,
}

/// Executes one instruction like [`Cpu::step`] and describes it.
///
/// # Errors
///
/// The same errors as [`Cpu::step`]; on error nothing is traced and the CPU
/// state is unchanged.
pub fn step_traced<M: Memory>(cpu: &mut Cpu, mem: &mut M) -> Result<(StepEvent, TraceRecord)> {
    let pc = cpu.pc;
    let (word, instruction) = cpu.fetch_decode(mem)?;

    // The effective address must be computed from the registers *before*
    // execution (`lw a0, 0(a0)` overwrites its own base).
    let planned = match instruction {
        Instruction::Load { rs1, imm, .. } => {
            Some(Planned::Load(cpu.reg(rs1).wrapping_add_signed(imm)))
        }
        Instruction::Store { op, rs1, rs2, imm } => Some(Planned::Store(
            op,
            cpu.reg(rs1).wrapping_add_signed(imm),
            cpu.reg(rs2),
        )),
        _ => None,
    };

    let event = cpu.execute(mem, instruction)?;

    let reg_write = instruction.rd().filter(|&rd| rd != 0).map(|reg| RegWrite {
        reg,
        value: cpu.reg(reg),
    });
    let mem_access = planned.map(|p| match p {
        Planned::Load(addr) => MemAccess::Load { addr },
        Planned::Store(op, addr, value) => {
            let (width, mask) = match op {
                StoreOp::Sb => (Width::Byte, 0xff),
                StoreOp::Sh => (Width::Half, 0xffff),
                StoreOp::Sw => (Width::Word, u32::MAX),
            };
            MemAccess::Store {
                addr,
                width,
                value: value & mask,
            }
        }
    });

    Ok((
        event,
        TraceRecord {
            pc,
            word,
            instruction,
            next_pc: cpu.pc,
            reg_write,
            mem_access,
        },
    ))
}

enum Planned {
    Load(u32),
    Store(StoreOp, u32, u32),
}

impl fmt::Display for TraceRecord {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut effects: Vec<String> = Vec::new();
        match (self.reg_write, self.mem_access) {
            (Some(w), Some(MemAccess::Load { addr })) => effects.push(format!(
                "{}={:#010x} <- [{addr:#010x}]",
                reg_name(w.reg),
                w.value
            )),
            (Some(w), _) => effects.push(format!("{}={:#010x}", reg_name(w.reg), w.value)),
            (None, Some(MemAccess::Load { addr })) => {
                // A load into x0 still reads memory.
                effects.push(format!("zero <- [{addr:#010x}]"));
            }
            (None, _) => {}
        }
        if let Some(MemAccess::Store { addr, width, value }) = self.mem_access {
            let digits = match width {
                Width::Byte => 2,
                Width::Half => 4,
                Width::Word => 8,
            };
            effects.push(format!("[{addr:#010x}] <- {value:#0w$x}", w = digits + 2));
        }
        if self.next_pc != self.pc.wrapping_add(4) {
            effects.push(format!("-> {:#010x}", self.next_pc));
        }
        let line = format!(
            "{:08x}  {:08x}  {:<28}  {}",
            self.pc,
            self.word,
            self.instruction.to_string(),
            effects.join("  ")
        );
        f.write_str(line.trim_end())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::{self as t, BASE, TestMemory};

    /// Runs `program` for `n` steps and returns the trace lines.
    fn trace(program: &[u32], preset: &[(u8, u32)], n: usize) -> Result<Vec<String>> {
        let mut mem = TestMemory::with_program(program);
        let mut cpu = Cpu::new(BASE);
        for &(r, v) in preset {
            cpu.set_reg(r, v);
        }
        let mut lines = Vec::new();
        for _ in 0..n {
            let (_, rec) = step_traced(&mut cpu, &mut mem)?;
            lines.push(rec.to_string());
        }
        Ok(lines)
    }

    #[test]
    fn register_write_is_shown() -> Result<()> {
        let lines = trace(&[0x02a0_0513], &[], 1)?;
        assert_eq!(
            lines,
            ["80000000  02a00513  addi a0, zero, 42             a0=0x0000002a"]
        );
        Ok(())
    }

    #[test]
    fn write_to_x0_is_not_shown() -> Result<()> {
        // addi zero, zero, 0 (nop)
        let lines = trace(&[0x0000_0013], &[], 1)?;
        assert_eq!(lines, ["80000000  00000013  addi zero, zero, 0"]);
        Ok(())
    }

    #[test]
    fn store_shows_address_and_truncated_value() -> Result<()> {
        // sb a2, 0(a1)
        let lines = trace(&[0x00c5_8023], &[(11, BASE + 0x100), (12, 0x1234_5641)], 1)?;
        assert_eq!(
            lines,
            ["80000000  00c58023  sb a2, 0(a1)                  [0x80000100] <- 0x41"]
        );
        Ok(())
    }

    #[test]
    fn load_uses_the_address_from_before_execution() -> Result<()> {
        // lw a0, 0(a0) with a0 pointing at the program itself
        let lines = trace(&[0x0005_2503], &[(10, BASE)], 1)?;
        assert_eq!(
            lines,
            ["80000000  00052503  lw a0, 0(a0)                  a0=0x00052503 <- [0x80000000]"]
        );
        Ok(())
    }

    #[test]
    fn taken_jump_shows_target_and_untaken_branch_does_not() -> Result<()> {
        // beq a0, zero, +8 (taken, a0 = 0), then bne a0, zero, +8 (not taken)
        let beq = 0x0005_0463;
        let bne = 0x0005_1463;
        let lines = trace(&[beq, 0, bne], &[], 1)?;
        assert_eq!(
            lines,
            ["80000000  00050463  beq a0, zero, 8               -> 0x80000008"]
        );
        let lines = trace(&[bne], &[], 1)?;
        assert_eq!(lines, ["80000000  00051463  bne a0, zero, 8"]);
        Ok(())
    }

    #[test]
    fn failing_step_traces_nothing_and_keeps_state() {
        let mut mem = TestMemory::with_program(&[0xffff_ffff]);
        let mut cpu = Cpu::new(BASE);
        assert!(step_traced(&mut cpu, &mut mem).is_err());
        assert_eq!(cpu.pc, BASE);
    }

    #[test]
    fn traced_and_plain_stepping_agree() -> Result<()> {
        let program = [t::addi(5, 0, 7), t::addi(6, 5, -3), t::ECALL];
        let mut mem_a = TestMemory::with_program(&program);
        let mut mem_b = TestMemory::with_program(&program);
        let mut a = Cpu::new(BASE);
        let mut b = Cpu::new(BASE);
        for _ in 0..3 {
            let ea = a.step(&mut mem_a)?;
            let (eb, _) = step_traced(&mut b, &mut mem_b)?;
            assert_eq!(ea, eb);
            assert_eq!(a, b);
        }
        Ok(())
    }
}
