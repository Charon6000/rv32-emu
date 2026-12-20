//! Test-only helpers: a tiny RV32I *encoder* and a flat memory.
//!
//! The encoder is written straight from the instruction-format diagrams in
//! the RISC-V spec, independently of the decoder, so round-trip tests catch
//! mistakes in either direction.

// Not every helper is used by every test.
#![allow(dead_code)]

use crate::bus::{Memory, Width};
use crate::error::{Error, Result};

/// Address where [`TestMemory`] starts.
pub const BASE: u32 = 0x8000_0000;

const OP_LOAD: u32 = 0x03;
const OP_IMM: u32 = 0x13;
const OP_AUIPC: u32 = 0x17;
const OP_STORE: u32 = 0x23;
const OP_REG: u32 = 0x33;
const OP_LUI: u32 = 0x37;
const OP_BRANCH: u32 = 0x63;
const OP_JALR: u32 = 0x67;
const OP_JAL: u32 = 0x6f;

// --- raw format encoders ---------------------------------------------------

pub fn r_type(funct7: u32, rs2: u32, rs1: u32, funct3: u32, rd: u32, opcode: u32) -> u32 {
    (funct7 << 25) | (rs2 << 20) | (rs1 << 15) | (funct3 << 12) | (rd << 7) | opcode
}

pub fn i_type(imm: i32, rs1: u32, funct3: u32, rd: u32, opcode: u32) -> u32 {
    (((imm as u32) & 0xfff) << 20) | (rs1 << 15) | (funct3 << 12) | (rd << 7) | opcode
}

pub fn s_type(imm: i32, rs2: u32, rs1: u32, funct3: u32, opcode: u32) -> u32 {
    let imm = imm as u32;
    (((imm >> 5) & 0x7f) << 25)
        | (rs2 << 20)
        | (rs1 << 15)
        | (funct3 << 12)
        | ((imm & 0x1f) << 7)
        | opcode
}

pub fn b_type(imm: i32, rs2: u32, rs1: u32, funct3: u32, opcode: u32) -> u32 {
    let imm = imm as u32;
    (((imm >> 12) & 1) << 31)
        | (((imm >> 5) & 0x3f) << 25)
        | (rs2 << 20)
        | (rs1 << 15)
        | (funct3 << 12)
        | (((imm >> 1) & 0xf) << 8)
        | (((imm >> 11) & 1) << 7)
        | opcode
}

pub fn u_type(imm: u32, rd: u32, opcode: u32) -> u32 {
    (imm & 0xffff_f000) | (rd << 7) | opcode
}

pub fn j_type(imm: i32, rd: u32, opcode: u32) -> u32 {
    let imm = imm as u32;
    (((imm >> 20) & 1) << 31)
        | (((imm >> 1) & 0x3ff) << 21)
        | (((imm >> 11) & 1) << 20)
        | (((imm >> 12) & 0xff) << 12)
        | (rd << 7)
        | opcode
}

// --- mnemonics -------------------------------------------------------------

pub fn lui(rd: u32, imm: u32) -> u32 {
    u_type(imm, rd, OP_LUI)
}
pub fn auipc(rd: u32, imm: u32) -> u32 {
    u_type(imm, rd, OP_AUIPC)
}
pub fn jal(rd: u32, imm: i32) -> u32 {
    j_type(imm, rd, OP_JAL)
}
pub fn jalr(rd: u32, rs1: u32, imm: i32) -> u32 {
    i_type(imm, rs1, 0, rd, OP_JALR)
}

pub fn beq(rs1: u32, rs2: u32, imm: i32) -> u32 {
    b_type(imm, rs2, rs1, 0b000, OP_BRANCH)
}
pub fn bne(rs1: u32, rs2: u32, imm: i32) -> u32 {
    b_type(imm, rs2, rs1, 0b001, OP_BRANCH)
}
pub fn blt(rs1: u32, rs2: u32, imm: i32) -> u32 {
    b_type(imm, rs2, rs1, 0b100, OP_BRANCH)
}
pub fn bge(rs1: u32, rs2: u32, imm: i32) -> u32 {
    b_type(imm, rs2, rs1, 0b101, OP_BRANCH)
}
pub fn bltu(rs1: u32, rs2: u32, imm: i32) -> u32 {
    b_type(imm, rs2, rs1, 0b110, OP_BRANCH)
}
pub fn bgeu(rs1: u32, rs2: u32, imm: i32) -> u32 {
    b_type(imm, rs2, rs1, 0b111, OP_BRANCH)
}

pub fn lb(rd: u32, rs1: u32, imm: i32) -> u32 {
    i_type(imm, rs1, 0b000, rd, OP_LOAD)
}
pub fn lh(rd: u32, rs1: u32, imm: i32) -> u32 {
    i_type(imm, rs1, 0b001, rd, OP_LOAD)
}
pub fn lw(rd: u32, rs1: u32, imm: i32) -> u32 {
    i_type(imm, rs1, 0b010, rd, OP_LOAD)
}
pub fn lbu(rd: u32, rs1: u32, imm: i32) -> u32 {
    i_type(imm, rs1, 0b100, rd, OP_LOAD)
}
pub fn lhu(rd: u32, rs1: u32, imm: i32) -> u32 {
    i_type(imm, rs1, 0b101, rd, OP_LOAD)
}

pub fn sb(rs2: u32, rs1: u32, imm: i32) -> u32 {
    s_type(imm, rs2, rs1, 0b000, OP_STORE)
}
pub fn sh(rs2: u32, rs1: u32, imm: i32) -> u32 {
    s_type(imm, rs2, rs1, 0b001, OP_STORE)
}
pub fn sw(rs2: u32, rs1: u32, imm: i32) -> u32 {
    s_type(imm, rs2, rs1, 0b010, OP_STORE)
}

pub fn addi(rd: u32, rs1: u32, imm: i32) -> u32 {
    i_type(imm, rs1, 0b000, rd, OP_IMM)
}
pub fn slti(rd: u32, rs1: u32, imm: i32) -> u32 {
    i_type(imm, rs1, 0b010, rd, OP_IMM)
}
pub fn sltiu(rd: u32, rs1: u32, imm: i32) -> u32 {
    i_type(imm, rs1, 0b011, rd, OP_IMM)
}
pub fn xori(rd: u32, rs1: u32, imm: i32) -> u32 {
    i_type(imm, rs1, 0b100, rd, OP_IMM)
}
pub fn ori(rd: u32, rs1: u32, imm: i32) -> u32 {
    i_type(imm, rs1, 0b110, rd, OP_IMM)
}
pub fn andi(rd: u32, rs1: u32, imm: i32) -> u32 {
    i_type(imm, rs1, 0b111, rd, OP_IMM)
}
pub fn slli(rd: u32, rs1: u32, shamt: u32) -> u32 {
    r_type(0b000_0000, shamt, rs1, 0b001, rd, OP_IMM)
}
pub fn srli(rd: u32, rs1: u32, shamt: u32) -> u32 {
    r_type(0b000_0000, shamt, rs1, 0b101, rd, OP_IMM)
}
pub fn srai(rd: u32, rs1: u32, shamt: u32) -> u32 {
    r_type(0b010_0000, shamt, rs1, 0b101, rd, OP_IMM)
}

pub fn add(rd: u32, rs1: u32, rs2: u32) -> u32 {
    r_type(0b000_0000, rs2, rs1, 0b000, rd, OP_REG)
}
pub fn sub(rd: u32, rs1: u32, rs2: u32) -> u32 {
    r_type(0b010_0000, rs2, rs1, 0b000, rd, OP_REG)
}
pub fn sll(rd: u32, rs1: u32, rs2: u32) -> u32 {
    r_type(0b000_0000, rs2, rs1, 0b001, rd, OP_REG)
}
pub fn slt(rd: u32, rs1: u32, rs2: u32) -> u32 {
    r_type(0b000_0000, rs2, rs1, 0b010, rd, OP_REG)
}
pub fn sltu(rd: u32, rs1: u32, rs2: u32) -> u32 {
    r_type(0b000_0000, rs2, rs1, 0b011, rd, OP_REG)
}
pub fn xor(rd: u32, rs1: u32, rs2: u32) -> u32 {
    r_type(0b000_0000, rs2, rs1, 0b100, rd, OP_REG)
}
pub fn srl(rd: u32, rs1: u32, rs2: u32) -> u32 {
    r_type(0b000_0000, rs2, rs1, 0b101, rd, OP_REG)
}
pub fn sra(rd: u32, rs1: u32, rs2: u32) -> u32 {
    r_type(0b010_0000, rs2, rs1, 0b101, rd, OP_REG)
}
pub fn or(rd: u32, rs1: u32, rs2: u32) -> u32 {
    r_type(0b000_0000, rs2, rs1, 0b110, rd, OP_REG)
}
pub fn and(rd: u32, rs1: u32, rs2: u32) -> u32 {
    r_type(0b000_0000, rs2, rs1, 0b111, rd, OP_REG)
}

pub const ECALL: u32 = 0x0000_0073;
pub const EBREAK: u32 = 0x0010_0073;
pub const FENCE: u32 = 0x0ff0_000f;
pub const FENCE_I: u32 = 0x0000_100f;

// --- memory ----------------------------------------------------------------

/// 64 KiB of flat little-endian memory starting at [`BASE`].
pub struct TestMemory {
    bytes: Vec<u8>,
}

impl TestMemory {
    /// Creates zeroed memory and copies `program` to its start.
    pub fn with_program(program: &[u32]) -> Self {
        let mut bytes = vec![0u8; 0x1_0000];
        for (i, word) in program.iter().enumerate() {
            let at = i * 4;
            if let Some(dst) = bytes.get_mut(at..at + 4) {
                dst.copy_from_slice(&word.to_le_bytes());
            }
        }
        Self { bytes }
    }

    fn range(&self, addr: u32, width: Width) -> Result<std::ops::Range<usize>> {
        let unmapped = Error::Unmapped { addr };
        let start = usize::try_from(addr.checked_sub(BASE).ok_or(unmapped)?)
            .map_err(|_| Error::Unmapped { addr })?;
        let end = start + width.bytes();
        if end > self.bytes.len() {
            return Err(Error::Unmapped { addr });
        }
        Ok(start..end)
    }
}

impl Memory for TestMemory {
    fn load(&mut self, addr: u32, width: Width) -> Result<u32> {
        let range = self.range(addr, width)?;
        let slice = self.bytes.get(range).ok_or(Error::Unmapped { addr })?;
        Ok(slice
            .iter()
            .rev()
            .fold(0u32, |acc, &b| (acc << 8) | u32::from(b)))
    }

    fn store(&mut self, addr: u32, width: Width, value: u32) -> Result<()> {
        let range = self.range(addr, width)?;
        let len = range.len();
        let slice = self.bytes.get_mut(range).ok_or(Error::Unmapped { addr })?;
        let le = value.to_le_bytes();
        slice.copy_from_slice(le.get(..len).ok_or(Error::Unmapped { addr })?);
        Ok(())
    }
}
