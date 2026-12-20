//! The RV32I hart: register file, program counter and execution.
//!
//! [`Cpu::step`] runs the classic fetch -> decode -> execute cycle for one
//! instruction against any [`Memory`]. If an instruction fails (illegal
//! encoding, unmapped address, misaligned jump target), the error is returned
//! and the architectural state is left as it was before that instruction:
//! the program counter is unchanged and no register has been written.

use crate::bus::{Memory, Width};
use crate::decode::{AluOp, BranchOp, Instruction, LoadOp, StoreOp, decode};
use crate::error::{Error, Result};

/// What happened during a successful [`Cpu::step`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StepEvent {
    /// A regular instruction was executed.
    Executed,
    /// An `ecall` was executed. The PC already points past it, so the
    /// caller can handle the call (for example, exit) and keep stepping.
    Ecall,
    /// An `ebreak` was executed. The PC already points past it.
    Ebreak,
}

/// Architectural state of a single RV32I hart.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Cpu {
    regs: [u32; 32],
    /// Program counter.
    pub pc: u32,
}

impl Cpu {
    /// Creates a CPU with all registers zeroed and the PC set to `entry`.
    #[must_use]
    pub fn new(entry: u32) -> Self {
        Self {
            regs: [0; 32],
            pc: entry,
        }
    }

    /// Reads register `index`. `x0` always reads as zero.
    #[must_use]
    pub fn reg(&self, index: u8) -> u32 {
        if index == 0 {
            0
        } else {
            self.regs.get(usize::from(index)).copied().unwrap_or(0)
        }
    }

    /// Writes register `index`. Writes to `x0` are ignored.
    pub fn set_reg(&mut self, index: u8, value: u32) {
        if index == 0 {
            return;
        }
        if let Some(slot) = self.regs.get_mut(usize::from(index)) {
            *slot = value;
        }
    }

    /// Executes a single instruction.
    ///
    /// # Errors
    ///
    /// - [`Error::MisalignedPc`] if the PC or a taken jump/branch target is
    ///   not 4-byte aligned,
    /// - [`Error::IllegalInstruction`] if the fetched word cannot be decoded,
    /// - [`Error::Unmapped`] (or any error from `mem`) for a failing
    ///   fetch, load or store.
    pub fn step<M: Memory>(&mut self, mem: &mut M) -> Result<StepEvent> {
        let (_, instruction) = self.fetch_decode(mem)?;
        self.execute(mem, instruction)
    }

    /// Fetches and decodes the instruction at the current PC without
    /// executing it. Returns the raw word and the decoded instruction.
    ///
    /// This is the first half of [`Cpu::step`] and fails with exactly the
    /// same errors (misaligned PC, failing fetch, illegal encoding).
    ///
    /// # Errors
    ///
    /// See [`Cpu::step`].
    pub fn fetch_decode<M: Memory>(&self, mem: &mut M) -> Result<(u32, Instruction)> {
        check_aligned(self.pc)?;
        let word = mem.load(self.pc, Width::Word)?;
        Ok((word, decode(word)?))
    }

    /// Executes an already decoded instruction located at the current PC
    /// (the second half of [`Cpu::step`]; `instruction` must be what
    /// [`Cpu::fetch_decode`] returned for the current PC).
    ///
    /// # Errors
    ///
    /// See [`Cpu::step`] (apart from the errors of the fetch itself).
    pub fn execute<M: Memory>(
        &mut self,
        mem: &mut M,
        instruction: Instruction,
    ) -> Result<StepEvent> {
        let pc = self.pc;
        let next = pc.wrapping_add(4);
        let mut new_pc = next;
        let mut event = StepEvent::Executed;

        match instruction {
            Instruction::Lui { rd, imm } => self.set_reg(rd, imm),
            Instruction::Auipc { rd, imm } => self.set_reg(rd, pc.wrapping_add(imm)),
            Instruction::Jal { rd, imm } => {
                new_pc = check_aligned(pc.wrapping_add_signed(imm))?;
                self.set_reg(rd, next);
            }
            Instruction::Jalr { rd, rs1, imm } => {
                // The target is computed from rs1 *before* rd is written,
                // so `jalr x1, 0(x1)` works. Bit 0 is cleared by definition.
                let target = self.reg(rs1).wrapping_add_signed(imm) & !1;
                new_pc = check_aligned(target)?;
                self.set_reg(rd, next);
            }
            Instruction::Branch { op, rs1, rs2, imm } => {
                if branch_taken(op, self.reg(rs1), self.reg(rs2)) {
                    new_pc = check_aligned(pc.wrapping_add_signed(imm))?;
                }
            }
            Instruction::Load { op, rd, rs1, imm } => {
                let addr = self.reg(rs1).wrapping_add_signed(imm);
                let value = load(mem, op, addr)?;
                self.set_reg(rd, value);
            }
            Instruction::Store { op, rs1, rs2, imm } => {
                let addr = self.reg(rs1).wrapping_add_signed(imm);
                store(mem, op, addr, self.reg(rs2))?;
            }
            Instruction::OpImm { op, rd, rs1, imm } => {
                self.set_reg(rd, alu(op, self.reg(rs1), imm as u32));
            }
            Instruction::Op { op, rd, rs1, rs2 } => {
                self.set_reg(rd, alu(op, self.reg(rs1), self.reg(rs2)));
            }
            Instruction::Fence | Instruction::FenceI => {}
            Instruction::Ecall => event = StepEvent::Ecall,
            Instruction::Ebreak => event = StepEvent::Ebreak,
        }

        self.pc = new_pc;
        Ok(event)
    }
}

/// Instructions must be 4-byte aligned (no compressed extension).
fn check_aligned(addr: u32) -> Result<u32> {
    if addr & 0b11 == 0 {
        Ok(addr)
    } else {
        Err(Error::MisalignedPc { addr })
    }
}

/// Sign-extends the low `bits` bits of `value` to 32 bits.
fn sign_extend(value: u32, bits: u32) -> u32 {
    let shift = 32 - bits;
    (((value << shift) as i32) >> shift) as u32
}

fn alu(op: AluOp, a: u32, b: u32) -> u32 {
    match op {
        AluOp::Add => a.wrapping_add(b),
        AluOp::Sub => a.wrapping_sub(b),
        // `wrapping_shl/shr` use only the low 5 bits of the shift amount,
        // exactly as RV32 specifies.
        AluOp::Sll => a.wrapping_shl(b),
        AluOp::Slt => u32::from((a as i32) < (b as i32)),
        AluOp::Sltu => u32::from(a < b),
        AluOp::Xor => a ^ b,
        AluOp::Srl => a.wrapping_shr(b),
        AluOp::Sra => (a as i32).wrapping_shr(b) as u32,
        AluOp::Or => a | b,
        AluOp::And => a & b,
    }
}

fn branch_taken(op: BranchOp, a: u32, b: u32) -> bool {
    match op {
        BranchOp::Beq => a == b,
        BranchOp::Bne => a != b,
        BranchOp::Blt => (a as i32) < (b as i32),
        BranchOp::Bge => (a as i32) >= (b as i32),
        BranchOp::Bltu => a < b,
        BranchOp::Bgeu => a >= b,
    }
}

fn load<M: Memory>(mem: &mut M, op: LoadOp, addr: u32) -> Result<u32> {
    Ok(match op {
        LoadOp::Lb => sign_extend(mem.load(addr, Width::Byte)?, 8),
        LoadOp::Lh => sign_extend(mem.load(addr, Width::Half)?, 16),
        LoadOp::Lw => mem.load(addr, Width::Word)?,
        LoadOp::Lbu => mem.load(addr, Width::Byte)?,
        LoadOp::Lhu => mem.load(addr, Width::Half)?,
    })
}

fn store<M: Memory>(mem: &mut M, op: StoreOp, addr: u32, value: u32) -> Result<()> {
    match op {
        StoreOp::Sb => mem.store(addr, Width::Byte, value & 0xff),
        StoreOp::Sh => mem.store(addr, Width::Half, value & 0xffff),
        StoreOp::Sw => mem.store(addr, Width::Word, value),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::{self as t, BASE, TestMemory};

    /// Runs `program` (which must end in `ecall`) with some registers preset.
    fn run(program: &[u32], preset: &[(u8, u32)]) -> Result<(Cpu, TestMemory)> {
        let mut mem = TestMemory::with_program(program);
        let mut cpu = Cpu::new(BASE);
        for &(reg, value) in preset {
            cpu.set_reg(reg, value);
        }
        for _ in 0..10_000 {
            if cpu.step(&mut mem)? == StepEvent::Ecall {
                return Ok((cpu, mem));
            }
        }
        panic!("program did not reach ecall");
    }

    // --- register file -----------------------------------------------------

    #[test]
    fn x0_is_hardwired_to_zero() {
        let mut cpu = Cpu::new(BASE);
        cpu.set_reg(0, 0xdead_beef);
        assert_eq!(cpu.reg(0), 0);
    }

    #[test]
    fn registers_hold_values() {
        let mut cpu = Cpu::new(0);
        cpu.set_reg(5, 42);
        assert_eq!(cpu.reg(5), 42);
    }

    #[test]
    fn new_sets_entry_point() {
        assert_eq!(Cpu::new(BASE).pc, BASE);
    }

    #[test]
    fn instruction_writing_x0_is_discarded() -> Result<()> {
        let (cpu, _) = run(&[t::addi(0, 0, 5), t::add(1, 0, 0), t::ECALL], &[])?;
        assert_eq!(cpu.reg(0), 0);
        assert_eq!(cpu.reg(1), 0);
        Ok(())
    }

    // --- arithmetic and logic ----------------------------------------------

    #[test]
    fn add_and_sub() -> Result<()> {
        let program = [
            t::addi(1, 0, 5),
            t::addi(2, 0, 7),
            t::add(3, 1, 2),
            t::sub(4, 1, 2),
            t::ECALL,
        ];
        let (cpu, _) = run(&program, &[])?;
        assert_eq!(cpu.reg(3), 12);
        assert_eq!(cpu.reg(4), 0xffff_fffe); // 5 - 7 = -2
        Ok(())
    }

    #[test]
    fn arithmetic_wraps_around() -> Result<()> {
        let program = [
            t::addi(2, 1, 1), // 0xffff_ffff + 1
            t::sub(3, 0, 1),  // 0 - 0xffff_ffff
            t::addi(5, 4, 1), // i32::MAX + 1
            t::ECALL,
        ];
        let (cpu, _) = run(&program, &[(1, 0xffff_ffff), (4, 0x7fff_ffff)])?;
        assert_eq!(cpu.reg(2), 0);
        assert_eq!(cpu.reg(3), 1);
        assert_eq!(cpu.reg(5), 0x8000_0000);
        Ok(())
    }

    #[test]
    fn logic_ops_and_immediate_sign_extension() -> Result<()> {
        let program = [
            t::andi(2, 1, -16), // imm = 0xffff_fff0
            t::ori(3, 1, 0x0f),
            t::xori(4, 1, -1), // bitwise NOT
            t::and(5, 1, 6),
            t::or(7, 1, 6),
            t::xor(8, 1, 6),
            t::ECALL,
        ];
        let (cpu, _) = run(&program, &[(1, 0x0000_00f5), (6, 0x0000_ff0f)])?;
        assert_eq!(cpu.reg(2), 0x0000_00f0);
        assert_eq!(cpu.reg(3), 0x0000_00ff);
        assert_eq!(cpu.reg(4), 0xffff_ff0a);
        assert_eq!(cpu.reg(5), 0x0000_0005);
        assert_eq!(cpu.reg(7), 0x0000_ffff);
        assert_eq!(cpu.reg(8), 0x0000_fffa);
        Ok(())
    }

    #[test]
    fn shifts() -> Result<()> {
        let program = [
            t::slli(2, 1, 4),
            t::srli(3, 1, 1),
            t::srai(4, 1, 1),
            t::sll(5, 6, 7),
            t::srl(8, 1, 7),
            t::sra(9, 1, 7),
            t::ECALL,
        ];
        // x1 = -8, x6 = 1, x7 = 33 (only the low 5 bits count: shift by 1)
        let (cpu, _) = run(&program, &[(1, 0xffff_fff8), (6, 1), (7, 33)])?;
        assert_eq!(cpu.reg(2), 0xffff_ff80);
        assert_eq!(cpu.reg(3), 0x7fff_fffc); // logical: zero filled
        assert_eq!(cpu.reg(4), 0xffff_fffc); // arithmetic: sign filled
        assert_eq!(cpu.reg(5), 2);
        assert_eq!(cpu.reg(8), 0x7fff_fffc);
        assert_eq!(cpu.reg(9), 0xffff_fffc);
        Ok(())
    }

    #[test]
    fn shift_by_31_boundary() -> Result<()> {
        let program = [
            t::slli(2, 1, 31),
            t::srli(3, 1, 31),
            t::srai(4, 1, 31),
            t::ECALL,
        ];
        let (cpu, _) = run(&program, &[(1, 0x8000_0001)])?;
        assert_eq!(cpu.reg(2), 0x8000_0000);
        assert_eq!(cpu.reg(3), 1);
        assert_eq!(cpu.reg(4), 0xffff_ffff);
        Ok(())
    }

    #[test]
    fn set_less_than_signed_and_unsigned() -> Result<()> {
        let program = [
            t::slt(3, 1, 2),    // -1 < 1 signed   -> 1
            t::sltu(4, 1, 2),   // 0xffff_ffff < 1 -> 0
            t::slti(5, 1, 0),   // -1 < 0          -> 1
            t::sltiu(6, 2, -1), // 1 < 0xffff_ffff (imm sign-extended) -> 1
            t::sltiu(7, 2, 1),  // 1 < 1           -> 0
            t::ECALL,
        ];
        let (cpu, _) = run(&program, &[(1, 0xffff_ffff), (2, 1)])?;
        assert_eq!(cpu.reg(3), 1);
        assert_eq!(cpu.reg(4), 0);
        assert_eq!(cpu.reg(5), 1);
        assert_eq!(cpu.reg(6), 1);
        assert_eq!(cpu.reg(7), 0);
        Ok(())
    }

    #[test]
    fn lui_and_auipc() -> Result<()> {
        let program = [
            t::lui(1, 0x1234_5000),
            t::auipc(2, 0x1000), // executed at BASE + 4
            t::lui(3, 0xffff_f000),
            t::ECALL,
        ];
        let (cpu, _) = run(&program, &[])?;
        assert_eq!(cpu.reg(1), 0x1234_5000);
        assert_eq!(cpu.reg(2), BASE + 4 + 0x1000);
        assert_eq!(cpu.reg(3), 0xffff_f000);
        Ok(())
    }

    // --- control flow ------------------------------------------------------

    /// Runs `branch` against `a` and `b`; returns whether it was taken.
    fn branch_is_taken(branch: fn(u32, u32, i32) -> u32, a: u32, b: u32) -> Result<bool> {
        let program = [
            branch(1, 2, 8),  // taken -> skips the addi
            t::addi(3, 0, 1), // marker
            t::ECALL,
        ];
        let (cpu, _) = run(&program, &[(1, a), (2, b)])?;
        Ok(cpu.reg(3) == 0)
    }

    #[test]
    fn branch_conditions() -> Result<()> {
        let neg = 0xffff_ffff; // -1 signed, u32::MAX unsigned
        assert!(branch_is_taken(t::beq, 5, 5)?);
        assert!(!branch_is_taken(t::beq, 5, 6)?);
        assert!(branch_is_taken(t::bne, 5, 6)?);
        assert!(!branch_is_taken(t::bne, 5, 5)?);

        assert!(branch_is_taken(t::blt, neg, 1)?); // -1 < 1
        assert!(!branch_is_taken(t::bltu, neg, 1)?); // u32::MAX < 1 is false
        assert!(!branch_is_taken(t::bge, neg, 1)?); // -1 >= 1 is false
        assert!(branch_is_taken(t::bgeu, neg, 1)?); // u32::MAX >= 1
        assert!(branch_is_taken(t::bge, 3, 3)?);
        assert!(branch_is_taken(t::bgeu, 3, 3)?);
        assert!(!branch_is_taken(t::blt, 3, 3)?);
        assert!(!branch_is_taken(t::bltu, 3, 3)?);
        Ok(())
    }

    #[test]
    fn backward_branch_loop() -> Result<()> {
        // x1 counts 3 -> 0, x2 accumulates 10 per iteration
        let program = [
            t::addi(1, 0, 3),
            t::addi(2, 2, 10), // loop body, at BASE + 4
            t::addi(1, 1, -1),
            t::bne(1, 0, -8), // back to BASE + 4
            t::ECALL,
        ];
        let (cpu, _) = run(&program, &[])?;
        assert_eq!(cpu.reg(1), 0);
        assert_eq!(cpu.reg(2), 30);
        Ok(())
    }

    #[test]
    fn jal_and_jalr_link_and_jump() -> Result<()> {
        let program = [
            t::jal(1, 8),      // BASE+0 -> BASE+8, x1 = BASE+4
            t::addi(5, 0, 99), // skipped
            t::jalr(2, 3, 0),  // BASE+8 -> x3, x2 = BASE+12
            t::addi(6, 0, 99), // skipped
            t::ECALL,          // BASE+16
        ];
        // The low bit of the jalr target must be ignored.
        let (cpu, _) = run(&program, &[(3, BASE + 16 + 1)])?;
        assert_eq!(cpu.reg(1), BASE + 4);
        assert_eq!(cpu.reg(2), BASE + 12);
        assert_eq!(cpu.reg(5), 0);
        assert_eq!(cpu.reg(6), 0);
        Ok(())
    }

    #[test]
    fn jalr_reads_rs1_before_writing_rd() -> Result<()> {
        // jalr x1, 8(x1) with x1 = BASE: target = BASE + 8, x1 = BASE + 4
        let program = [t::jalr(1, 1, 8), t::addi(5, 0, 99), t::ECALL];
        let (cpu, _) = run(&program, &[(1, BASE)])?;
        assert_eq!(cpu.reg(1), BASE + 4);
        assert_eq!(cpu.reg(5), 0);
        Ok(())
    }

    #[test]
    fn misaligned_jump_target_is_an_error_and_changes_nothing() {
        let mut mem = TestMemory::with_program(&[t::jal(1, 2), t::ECALL]);
        let mut cpu = Cpu::new(BASE);
        assert_eq!(
            cpu.step(&mut mem),
            Err(Error::MisalignedPc { addr: BASE + 2 })
        );
        assert_eq!(cpu.pc, BASE);
        assert_eq!(cpu.reg(1), 0, "rd must not be written when the jump traps");
    }

    #[test]
    fn untaken_branch_to_misaligned_target_is_fine() -> Result<()> {
        let program = [t::beq(1, 2, 2), t::ECALL];
        let (cpu, _) = run(&program, &[(1, 1), (2, 2)])?;
        assert_eq!(cpu.pc, BASE + 8);
        Ok(())
    }

    #[test]
    fn misaligned_pc_is_an_error() {
        let mut mem = TestMemory::with_program(&[t::ECALL]);
        let mut cpu = Cpu::new(BASE + 2);
        assert_eq!(
            cpu.step(&mut mem),
            Err(Error::MisalignedPc { addr: BASE + 2 })
        );
    }

    // --- memory ------------------------------------------------------------

    #[test]
    fn loads_extend_correctly() -> Result<()> {
        let program = [
            t::addi(2, 0, -2), // 0xffff_fffe
            t::sw(2, 1, 0),
            t::lw(3, 1, 0),
            t::lb(4, 1, 0),  // byte 0xfe, sign-extended
            t::lbu(5, 1, 0), // byte 0xfe, zero-extended
            t::lh(6, 1, 0),  // half 0xfffe, sign-extended
            t::lhu(7, 1, 0), // half 0xfffe, zero-extended
            t::ECALL,
        ];
        let (cpu, _) = run(&program, &[(1, BASE + 0x100)])?;
        assert_eq!(cpu.reg(3), 0xffff_fffe);
        assert_eq!(cpu.reg(4), 0xffff_fffe);
        assert_eq!(cpu.reg(5), 0x0000_00fe);
        assert_eq!(cpu.reg(6), 0xffff_fffe);
        assert_eq!(cpu.reg(7), 0x0000_fffe);
        Ok(())
    }

    #[test]
    fn memory_is_little_endian_and_partial_stores_only_touch_their_bytes() -> Result<()> {
        let program = [
            t::lui(2, 0x1122_3000),
            t::addi(2, 2, 0x344), // x2 = 0x1122_3344
            t::sw(2, 1, 0),
            t::lbu(3, 1, 0), // lowest byte first: 0x44
            t::lbu(4, 1, 3), // 0x11
            t::lhu(5, 1, 2), // 0x1122
            t::addi(6, 0, 0x55),
            t::sb(6, 1, 1),
            t::lw(7, 1, 0), // 0x1122_5544
            t::sh(6, 1, 2),
            t::lw(8, 1, 0), // 0x0055_5544
            t::ECALL,
        ];
        let (cpu, _) = run(&program, &[(1, BASE + 0x100)])?;
        assert_eq!(cpu.reg(3), 0x44);
        assert_eq!(cpu.reg(4), 0x11);
        assert_eq!(cpu.reg(5), 0x1122);
        assert_eq!(cpu.reg(7), 0x1122_5544);
        assert_eq!(cpu.reg(8), 0x0055_5544);
        Ok(())
    }

    #[test]
    fn negative_load_store_offsets() -> Result<()> {
        let program = [
            t::addi(2, 0, 123),
            t::sw(2, 1, -4),
            t::lw(3, 1, -4),
            t::ECALL,
        ];
        let (cpu, mut mem) = run(&program, &[(1, BASE + 0x104)])?;
        assert_eq!(cpu.reg(3), 123);
        assert_eq!(mem.load(BASE + 0x100, Width::Word)?, 123);
        Ok(())
    }

    #[test]
    fn unmapped_access_is_an_error_and_changes_nothing() {
        let mut mem = TestMemory::with_program(&[t::lw(1, 0, 0), t::ECALL]);
        let mut cpu = Cpu::new(BASE);
        assert_eq!(cpu.step(&mut mem), Err(Error::Unmapped { addr: 0 }));
        assert_eq!(cpu.pc, BASE);
        assert_eq!(cpu.reg(1), 0);
    }

    #[test]
    fn fetching_from_unmapped_memory_is_an_error() {
        let mut mem = TestMemory::with_program(&[]);
        let mut cpu = Cpu::new(0x1000_0000);
        assert_eq!(
            cpu.step(&mut mem),
            Err(Error::Unmapped { addr: 0x1000_0000 })
        );
    }

    // --- system ------------------------------------------------------------

    #[test]
    fn illegal_instruction_is_an_error_and_changes_nothing() {
        let mut mem = TestMemory::with_program(&[0x0000_0000]);
        let mut cpu = Cpu::new(BASE);
        assert_eq!(
            cpu.step(&mut mem),
            Err(Error::IllegalInstruction { word: 0 })
        );
        assert_eq!(cpu.pc, BASE);
    }

    #[test]
    fn ecall_ebreak_and_fence_advance_the_pc() -> Result<()> {
        let mut mem = TestMemory::with_program(&[t::FENCE, t::EBREAK, t::ECALL]);
        let mut cpu = Cpu::new(BASE);
        assert_eq!(cpu.step(&mut mem)?, StepEvent::Executed);
        assert_eq!(cpu.step(&mut mem)?, StepEvent::Ebreak);
        assert_eq!(cpu.step(&mut mem)?, StepEvent::Ecall);
        assert_eq!(cpu.pc, BASE + 12);
        Ok(())
    }

    /// `fence.i` can be a no-op because every fetch reads memory: code that
    /// was just overwritten is what gets executed.
    #[test]
    fn fence_i_is_a_nop_and_self_modified_code_is_executed() -> Result<()> {
        let program = [
            t::lui(1, 0x0070_0000),
            t::addi(1, 1, 0x293), // x1 = encoding of `addi x5, x0, 7`
            t::auipc(2, 0),       // x2 = BASE + 8
            t::sw(1, 2, 16),      // overwrite the instruction at BASE + 24
            t::FENCE_I,
            t::addi(6, 0, 1),
            t::addi(5, 0, 99), // BASE + 24: replaced before it runs
            t::ECALL,
        ];
        assert_eq!(t::addi(5, 0, 7), 0x0070_0293, "test setup");
        let (cpu, _) = run(&program, &[])?;
        assert_eq!(cpu.reg(5), 7, "the patched instruction must be executed");
        assert_eq!(cpu.reg(6), 1);
        Ok(())
    }
}
