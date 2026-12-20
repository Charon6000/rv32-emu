//! Instruction decoding (RV32I base integer instruction set).
//!
//! [`decode`] turns a raw 32-bit word into an [`Instruction`]. All immediates
//! are decoded here (sign-extended and re-assembled from their scattered bit
//! positions), so the CPU never touches raw bit fields.
//!
//! Besides the base ISA, `fence.i` (from Zifencei) is accepted, as a no-op.
//!
//! Encodings that are reserved, or that belong to extensions this emulator
//! does not implement (M, A, C, Zicsr, ...), are rejected with
//! [`Error::IllegalInstruction`].

use std::fmt;

use crate::error::{Error, Result};

const OPCODE_LOAD: u32 = 0x03;
const OPCODE_MISC_MEM: u32 = 0x0f;
const OPCODE_OP_IMM: u32 = 0x13;
const OPCODE_AUIPC: u32 = 0x17;
const OPCODE_STORE: u32 = 0x23;
const OPCODE_OP: u32 = 0x33;
const OPCODE_LUI: u32 = 0x37;
const OPCODE_BRANCH: u32 = 0x63;
const OPCODE_JALR: u32 = 0x67;
const OPCODE_JAL: u32 = 0x6f;
const OPCODE_SYSTEM: u32 = 0x73;

const ECALL: u32 = 0x0000_0073;
const EBREAK: u32 = 0x0010_0073;

/// Integer ALU operation, shared by register-register and register-immediate forms.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AluOp {
    /// Addition (wrapping).
    Add,
    /// Subtraction (wrapping); register-register form only.
    Sub,
    /// Logical shift left.
    Sll,
    /// Set if less than (signed).
    Slt,
    /// Set if less than (unsigned).
    Sltu,
    /// Bitwise XOR.
    Xor,
    /// Logical shift right.
    Srl,
    /// Arithmetic shift right.
    Sra,
    /// Bitwise OR.
    Or,
    /// Bitwise AND.
    And,
}

/// Conditional branch comparison.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BranchOp {
    /// Equal.
    Beq,
    /// Not equal.
    Bne,
    /// Less than (signed).
    Blt,
    /// Greater or equal (signed).
    Bge,
    /// Less than (unsigned).
    Bltu,
    /// Greater or equal (unsigned).
    Bgeu,
}

/// Load flavour (access size and extension).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoadOp {
    /// Signed byte.
    Lb,
    /// Signed halfword.
    Lh,
    /// Word.
    Lw,
    /// Unsigned byte.
    Lbu,
    /// Unsigned halfword.
    Lhu,
}

/// Store flavour (access size).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StoreOp {
    /// Byte.
    Sb,
    /// Halfword.
    Sh,
    /// Word.
    Sw,
}

/// A decoded RV32I instruction.
///
/// Register fields (`rd`, `rs1`, `rs2`) are register numbers `0..=31`.
/// `imm` fields are fully decoded and sign-extended; for `Lui`/`Auipc` the
/// immediate is already shifted into the upper 20 bits. For shift-immediate
/// instructions (`slli`, `srli`, `srai`) `imm` holds the shift amount `0..=31`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Instruction {
    /// `lui rd, imm`: load upper immediate.
    Lui { rd: u8, imm: u32 },
    /// `auipc rd, imm`: add upper immediate to PC.
    Auipc { rd: u8, imm: u32 },
    /// `jal rd, offset`: jump and link.
    Jal { rd: u8, imm: i32 },
    /// `jalr rd, imm(rs1)`: indirect jump and link.
    Jalr { rd: u8, rs1: u8, imm: i32 },
    /// Conditional branch.
    Branch {
        op: BranchOp,
        rs1: u8,
        rs2: u8,
        imm: i32,
    },
    /// Load from memory.
    Load {
        op: LoadOp,
        rd: u8,
        rs1: u8,
        imm: i32,
    },
    /// Store to memory.
    Store {
        op: StoreOp,
        rs1: u8,
        rs2: u8,
        imm: i32,
    },
    /// Register-immediate ALU operation (`addi`, `slli`, ...).
    OpImm {
        op: AluOp,
        rd: u8,
        rs1: u8,
        imm: i32,
    },
    /// Register-register ALU operation (`add`, `sub`, ...).
    Op { op: AluOp, rd: u8, rs1: u8, rs2: u8 },
    /// `fence`: memory ordering (a no-op in this single-hart emulator).
    Fence,
    /// `fence.i`: instruction-fetch fence (a no-op: there is no instruction
    /// cache, every fetch reads memory, so self-modifying code just works).
    FenceI,
    /// `ecall`: environment call.
    Ecall,
    /// `ebreak`: breakpoint.
    Ebreak,
}

/// ABI names of the 32 integer registers, indexed by register number.
const REG_NAMES: [&str; 32] = [
    "zero", "ra", "sp", "gp", "tp", "t0", "t1", "t2", "s0", "s1", "a0", "a1", "a2", "a3", "a4",
    "a5", "a6", "a7", "s2", "s3", "s4", "s5", "s6", "s7", "s8", "s9", "s10", "s11", "t3", "t4",
    "t5", "t6",
];

/// ABI name (`a0`, `sp`, ...) of register `index`; `"?"` if out of range.
#[must_use]
pub fn reg_name(index: u8) -> &'static str {
    REG_NAMES.get(usize::from(index)).copied().unwrap_or("?")
}

impl AluOp {
    /// Mnemonic of the register-register form (`add`, `sra`, ...).
    #[must_use]
    pub fn mnemonic(self) -> &'static str {
        match self {
            Self::Add => "add",
            Self::Sub => "sub",
            Self::Sll => "sll",
            Self::Slt => "slt",
            Self::Sltu => "sltu",
            Self::Xor => "xor",
            Self::Srl => "srl",
            Self::Sra => "sra",
            Self::Or => "or",
            Self::And => "and",
        }
    }

    /// Mnemonic of the immediate form (`addi`, `srai`, ...).
    fn mnemonic_imm(self) -> &'static str {
        match self {
            Self::Add | Self::Sub => "addi",
            Self::Sll => "slli",
            Self::Slt => "slti",
            Self::Sltu => "sltiu",
            Self::Xor => "xori",
            Self::Srl => "srli",
            Self::Sra => "srai",
            Self::Or => "ori",
            Self::And => "andi",
        }
    }
}

impl BranchOp {
    fn mnemonic(self) -> &'static str {
        match self {
            Self::Beq => "beq",
            Self::Bne => "bne",
            Self::Blt => "blt",
            Self::Bge => "bge",
            Self::Bltu => "bltu",
            Self::Bgeu => "bgeu",
        }
    }
}

impl LoadOp {
    fn mnemonic(self) -> &'static str {
        match self {
            Self::Lb => "lb",
            Self::Lh => "lh",
            Self::Lw => "lw",
            Self::Lbu => "lbu",
            Self::Lhu => "lhu",
        }
    }
}

impl StoreOp {
    fn mnemonic(self) -> &'static str {
        match self {
            Self::Sb => "sb",
            Self::Sh => "sh",
            Self::Sw => "sw",
        }
    }
}

impl Instruction {
    /// The destination register, if the instruction has one.
    #[must_use]
    pub fn rd(&self) -> Option<u8> {
        match *self {
            Self::Lui { rd, .. }
            | Self::Auipc { rd, .. }
            | Self::Jal { rd, .. }
            | Self::Jalr { rd, .. }
            | Self::Load { rd, .. }
            | Self::OpImm { rd, .. }
            | Self::Op { rd, .. } => Some(rd),
            Self::Branch { .. }
            | Self::Store { .. }
            | Self::Fence
            | Self::FenceI
            | Self::Ecall
            | Self::Ebreak => None,
        }
    }
}

/// Disassembly in the style of `objdump -M no-aliases`: ABI register names,
/// no pseudo-instructions. Branch and `jal` offsets are printed as signed
/// decimal offsets relative to the instruction (not as absolute targets).
impl fmt::Display for Instruction {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let r = reg_name;
        match *self {
            Self::Lui { rd, imm } => write!(f, "lui {}, {:#x}", r(rd), imm >> 12),
            Self::Auipc { rd, imm } => write!(f, "auipc {}, {:#x}", r(rd), imm >> 12),
            Self::Jal { rd, imm } => write!(f, "jal {}, {imm}", r(rd)),
            Self::Jalr { rd, rs1, imm } => write!(f, "jalr {}, {imm}({})", r(rd), r(rs1)),
            Self::Branch { op, rs1, rs2, imm } => {
                write!(f, "{} {}, {}, {imm}", op.mnemonic(), r(rs1), r(rs2))
            }
            Self::Load { op, rd, rs1, imm } => {
                write!(f, "{} {}, {imm}({})", op.mnemonic(), r(rd), r(rs1))
            }
            Self::Store { op, rs1, rs2, imm } => {
                write!(f, "{} {}, {imm}({})", op.mnemonic(), r(rs2), r(rs1))
            }
            Self::OpImm { op, rd, rs1, imm } => {
                write!(f, "{} {}, {}, {imm}", op.mnemonic_imm(), r(rd), r(rs1))
            }
            Self::Op { op, rd, rs1, rs2 } => {
                write!(f, "{} {}, {}, {}", op.mnemonic(), r(rd), r(rs1), r(rs2))
            }
            Self::Fence => f.write_str("fence"),
            Self::FenceI => f.write_str("fence.i"),
            Self::Ecall => f.write_str("ecall"),
            Self::Ebreak => f.write_str("ebreak"),
        }
    }
}

/// Extracts the 7-bit major opcode from an instruction word.
#[must_use]
pub fn opcode(word: u32) -> u32 {
    word & 0x7f
}

// --- immediate extraction --------------------------------------------------
//
// Layouts from the RISC-V unprivileged spec, "RV32I base instruction formats".

/// Sign bit of the instruction replicated into all 32 bits (`0` or `u32::MAX`).
fn sign(word: u32) -> u32 {
    ((word as i32) >> 31) as u32
}

/// I-type: `imm[11:0] = inst[31:20]`.
fn imm_i(word: u32) -> i32 {
    (word as i32) >> 20
}

/// S-type: `imm[11:5] = inst[31:25]`, `imm[4:0] = inst[11:7]`.
fn imm_s(word: u32) -> i32 {
    (((word & 0xfe00_0000) as i32) >> 20) | (((word >> 7) & 0x1f) as i32)
}

/// B-type: `imm[12|10:5|4:1|11] = inst[31|30:25|11:8|7]`, bit 0 is zero.
fn imm_b(word: u32) -> i32 {
    ((sign(word) << 12) | ((word & 0x80) << 4) | ((word >> 20) & 0x7e0) | ((word >> 7) & 0x1e))
        as i32
}

/// U-type: `imm[31:12] = inst[31:12]`.
fn imm_u(word: u32) -> u32 {
    word & 0xffff_f000
}

/// J-type: `imm[20|10:1|11|19:12] = inst[31|30:21|20|19:12]`, bit 0 is zero.
fn imm_j(word: u32) -> i32 {
    ((sign(word) << 20) | (word & 0x000f_f000) | ((word >> 9) & 0x800) | ((word >> 20) & 0x7fe))
        as i32
}

/// Decodes one 32-bit instruction word.
///
/// # Errors
///
/// Returns [`Error::IllegalInstruction`] if `word` is not a valid RV32I
/// instruction (reserved encoding, or an unsupported extension).
pub fn decode(word: u32) -> Result<Instruction> {
    let illegal = || Error::IllegalInstruction { word };

    let rd = ((word >> 7) & 0x1f) as u8;
    let funct3 = (word >> 12) & 0x7;
    let rs1 = ((word >> 15) & 0x1f) as u8;
    let rs2 = ((word >> 20) & 0x1f) as u8;
    let funct7 = word >> 25;

    match opcode(word) {
        OPCODE_LUI => Ok(Instruction::Lui {
            rd,
            imm: imm_u(word),
        }),
        OPCODE_AUIPC => Ok(Instruction::Auipc {
            rd,
            imm: imm_u(word),
        }),
        OPCODE_JAL => Ok(Instruction::Jal {
            rd,
            imm: imm_j(word),
        }),
        OPCODE_JALR if funct3 == 0 => Ok(Instruction::Jalr {
            rd,
            rs1,
            imm: imm_i(word),
        }),
        OPCODE_BRANCH => {
            let op = match funct3 {
                0b000 => BranchOp::Beq,
                0b001 => BranchOp::Bne,
                0b100 => BranchOp::Blt,
                0b101 => BranchOp::Bge,
                0b110 => BranchOp::Bltu,
                0b111 => BranchOp::Bgeu,
                _ => return Err(illegal()),
            };
            Ok(Instruction::Branch {
                op,
                rs1,
                rs2,
                imm: imm_b(word),
            })
        }
        OPCODE_LOAD => {
            let op = match funct3 {
                0b000 => LoadOp::Lb,
                0b001 => LoadOp::Lh,
                0b010 => LoadOp::Lw,
                0b100 => LoadOp::Lbu,
                0b101 => LoadOp::Lhu,
                _ => return Err(illegal()),
            };
            Ok(Instruction::Load {
                op,
                rd,
                rs1,
                imm: imm_i(word),
            })
        }
        OPCODE_STORE => {
            let op = match funct3 {
                0b000 => StoreOp::Sb,
                0b001 => StoreOp::Sh,
                0b010 => StoreOp::Sw,
                _ => return Err(illegal()),
            };
            Ok(Instruction::Store {
                op,
                rs1,
                rs2,
                imm: imm_s(word),
            })
        }
        OPCODE_OP_IMM => {
            // Shift-immediates carry the shift amount in the rs2 field and
            // use funct7 to tell logical from arithmetic shifts.
            let (op, imm) = match funct3 {
                0b000 => (AluOp::Add, imm_i(word)),
                0b010 => (AluOp::Slt, imm_i(word)),
                0b011 => (AluOp::Sltu, imm_i(word)),
                0b100 => (AluOp::Xor, imm_i(word)),
                0b110 => (AluOp::Or, imm_i(word)),
                0b111 => (AluOp::And, imm_i(word)),
                0b001 if funct7 == 0b000_0000 => (AluOp::Sll, i32::from(rs2)),
                0b101 if funct7 == 0b000_0000 => (AluOp::Srl, i32::from(rs2)),
                0b101 if funct7 == 0b010_0000 => (AluOp::Sra, i32::from(rs2)),
                _ => return Err(illegal()),
            };
            Ok(Instruction::OpImm { op, rd, rs1, imm })
        }
        OPCODE_OP => {
            let op = match (funct7, funct3) {
                (0b000_0000, 0b000) => AluOp::Add,
                (0b010_0000, 0b000) => AluOp::Sub,
                (0b000_0000, 0b001) => AluOp::Sll,
                (0b000_0000, 0b010) => AluOp::Slt,
                (0b000_0000, 0b011) => AluOp::Sltu,
                (0b000_0000, 0b100) => AluOp::Xor,
                (0b000_0000, 0b101) => AluOp::Srl,
                (0b010_0000, 0b101) => AluOp::Sra,
                (0b000_0000, 0b110) => AluOp::Or,
                (0b000_0000, 0b111) => AluOp::And,
                _ => return Err(illegal()),
            };
            Ok(Instruction::Op { op, rd, rs1, rs2 })
        }
        // The reserved fields (rd, rs1, imm) of both fences must be ignored.
        OPCODE_MISC_MEM => match funct3 {
            0b000 => Ok(Instruction::Fence),
            0b001 => Ok(Instruction::FenceI),
            _ => Err(illegal()),
        },
        OPCODE_SYSTEM => match word {
            ECALL => Ok(Instruction::Ecall),
            EBREAK => Ok(Instruction::Ebreak),
            _ => Err(illegal()), // CSR instructions are not supported
        },
        _ => Err(illegal()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil as t;

    /// Encoder taking three register/shift-amount operands.
    type Encode3 = fn(u32, u32, u32) -> u32;
    /// Encoder taking two registers and a signed immediate.
    type EncodeImm = fn(u32, u32, i32) -> u32;

    #[test]
    fn opcode_of_addi_is_op_imm() {
        // addi x1, x0, 1
        let word = 0x0010_0093;
        assert_eq!(opcode(word), 0b001_0011);
    }

    /// Words taken from real assembler output (not produced by our encoder).
    #[test]
    fn decodes_known_encodings() {
        let cases = [
            (
                0x0010_0093,
                Instruction::OpImm {
                    op: AluOp::Add,
                    rd: 1,
                    rs1: 0,
                    imm: 1,
                },
            ),
            (
                0xfff0_0093, // addi x1, x0, -1
                Instruction::OpImm {
                    op: AluOp::Add,
                    rd: 1,
                    rs1: 0,
                    imm: -1,
                },
            ),
            (
                0x0020_81b3, // add x3, x1, x2
                Instruction::Op {
                    op: AluOp::Add,
                    rd: 3,
                    rs1: 1,
                    rs2: 2,
                },
            ),
            (
                0x4020_81b3, // sub x3, x1, x2
                Instruction::Op {
                    op: AluOp::Sub,
                    rd: 3,
                    rs1: 1,
                    rs2: 2,
                },
            ),
            (
                0x1234_52b7, // lui x5, 0x12345
                Instruction::Lui {
                    rd: 5,
                    imm: 0x1234_5000,
                },
            ),
            (
                0x0000_1097, // auipc x1, 1
                Instruction::Auipc { rd: 1, imm: 0x1000 },
            ),
            (
                0x0080_a103, // lw x2, 8(x1)
                Instruction::Load {
                    op: LoadOp::Lw,
                    rd: 2,
                    rs1: 1,
                    imm: 8,
                },
            ),
            (
                0xfff3_4283, // lbu x5, -1(x6)
                Instruction::Load {
                    op: LoadOp::Lbu,
                    rd: 5,
                    rs1: 6,
                    imm: -1,
                },
            ),
            (
                0x0020_a423, // sw x2, 8(x1)
                Instruction::Store {
                    op: StoreOp::Sw,
                    rs1: 1,
                    rs2: 2,
                    imm: 8,
                },
            ),
            (
                0x0020_8463, // beq x1, x2, +8
                Instruction::Branch {
                    op: BranchOp::Beq,
                    rs1: 1,
                    rs2: 2,
                    imm: 8,
                },
            ),
            (
                0xfe00_0ee3, // beq x0, x0, -4
                Instruction::Branch {
                    op: BranchOp::Beq,
                    rs1: 0,
                    rs2: 0,
                    imm: -4,
                },
            ),
            (0x0010_00ef, Instruction::Jal { rd: 1, imm: 2048 }), // jal x1, 2048
            (0xffdf_f06f, Instruction::Jal { rd: 0, imm: -4 }),   // j -4
            (
                0x0000_8067, // ret (jalr x0, 0(x1))
                Instruction::Jalr {
                    rd: 0,
                    rs1: 1,
                    imm: 0,
                },
            ),
            (
                0x0030_9093, // slli x1, x1, 3
                Instruction::OpImm {
                    op: AluOp::Sll,
                    rd: 1,
                    rs1: 1,
                    imm: 3,
                },
            ),
            (
                0x4030_d093, // srai x1, x1, 3
                Instruction::OpImm {
                    op: AluOp::Sra,
                    rd: 1,
                    rs1: 1,
                    imm: 3,
                },
            ),
            (0x0ff0_000f, Instruction::Fence),
            (0x0000_100f, Instruction::FenceI),
            (0x0000_0073, Instruction::Ecall),
            (0x0010_0073, Instruction::Ebreak),
        ];
        for (word, expected) in cases {
            assert_eq!(decode(word), Ok(expected), "word {word:#010x}");
        }
    }

    #[test]
    fn register_register_ops_round_trip() {
        let ops: [(Encode3, AluOp); 10] = [
            (t::add, AluOp::Add),
            (t::sub, AluOp::Sub),
            (t::sll, AluOp::Sll),
            (t::slt, AluOp::Slt),
            (t::sltu, AluOp::Sltu),
            (t::xor, AluOp::Xor),
            (t::srl, AluOp::Srl),
            (t::sra, AluOp::Sra),
            (t::or, AluOp::Or),
            (t::and, AluOp::And),
        ];
        for (encode, op) in ops {
            assert_eq!(
                decode(encode(31, 17, 9)),
                Ok(Instruction::Op {
                    op,
                    rd: 31,
                    rs1: 17,
                    rs2: 9
                })
            );
        }
    }

    #[test]
    fn register_immediate_ops_round_trip() {
        let ops: [(EncodeImm, AluOp); 6] = [
            (t::addi, AluOp::Add),
            (t::slti, AluOp::Slt),
            (t::sltiu, AluOp::Sltu),
            (t::xori, AluOp::Xor),
            (t::ori, AluOp::Or),
            (t::andi, AluOp::And),
        ];
        for (encode, op) in ops {
            for imm in [-2048, -1, 0, 1, 2047] {
                assert_eq!(
                    decode(encode(4, 5, imm)),
                    Ok(Instruction::OpImm {
                        op,
                        rd: 4,
                        rs1: 5,
                        imm
                    })
                );
            }
        }
    }

    #[test]
    fn shift_immediates_round_trip() {
        let ops: [(Encode3, AluOp); 3] = [
            (t::slli, AluOp::Sll),
            (t::srli, AluOp::Srl),
            (t::srai, AluOp::Sra),
        ];
        for (encode, op) in ops {
            for shamt in [0, 1, 17, 31] {
                assert_eq!(
                    decode(encode(2, 3, shamt)),
                    Ok(Instruction::OpImm {
                        op,
                        rd: 2,
                        rs1: 3,
                        imm: shamt as i32
                    })
                );
            }
        }
    }

    #[test]
    fn branch_immediates_cover_every_bit() {
        let ops: [(EncodeImm, BranchOp); 6] = [
            (t::beq, BranchOp::Beq),
            (t::bne, BranchOp::Bne),
            (t::blt, BranchOp::Blt),
            (t::bge, BranchOp::Bge),
            (t::bltu, BranchOp::Bltu),
            (t::bgeu, BranchOp::Bgeu),
        ];
        for (encode, op) in ops {
            for imm in [-4096, -2050, -8, -2, 0, 2, 8, 2046, 2048, 4094] {
                assert_eq!(
                    decode(encode(7, 8, imm)),
                    Ok(Instruction::Branch {
                        op,
                        rs1: 7,
                        rs2: 8,
                        imm
                    }),
                    "imm {imm}"
                );
            }
        }
    }

    #[test]
    fn jal_immediates_cover_every_bit() {
        for imm in [-1_048_576, -4096, -4, -2, 0, 2, 2046, 2048, 4096, 1_048_574] {
            assert_eq!(
                decode(t::jal(1, imm)),
                Ok(Instruction::Jal { rd: 1, imm }),
                "imm {imm}"
            );
        }
    }

    #[test]
    fn load_and_store_round_trip() {
        let loads: [(EncodeImm, LoadOp); 5] = [
            (t::lb, LoadOp::Lb),
            (t::lh, LoadOp::Lh),
            (t::lw, LoadOp::Lw),
            (t::lbu, LoadOp::Lbu),
            (t::lhu, LoadOp::Lhu),
        ];
        for (encode, op) in loads {
            for imm in [-2048, -1, 0, 31, 32, 2047] {
                assert_eq!(
                    decode(encode(3, 4, imm)),
                    Ok(Instruction::Load {
                        op,
                        rd: 3,
                        rs1: 4,
                        imm
                    })
                );
            }
        }
        let stores: [(EncodeImm, StoreOp); 3] = [
            (t::sb, StoreOp::Sb),
            (t::sh, StoreOp::Sh),
            (t::sw, StoreOp::Sw),
        ];
        for (encode, op) in stores {
            for imm in [-2048, -1, 0, 31, 32, 2047] {
                assert_eq!(
                    decode(encode(6, 5, imm)),
                    Ok(Instruction::Store {
                        op,
                        rs1: 5,
                        rs2: 6,
                        imm
                    })
                );
            }
        }
    }

    #[test]
    fn upper_immediates_keep_only_the_top_20_bits() {
        assert_eq!(
            decode(t::lui(9, 0xdead_b000)),
            Ok(Instruction::Lui {
                rd: 9,
                imm: 0xdead_b000
            })
        );
        assert_eq!(
            decode(t::auipc(9, 0xffff_f000)),
            Ok(Instruction::Auipc {
                rd: 9,
                imm: 0xffff_f000
            })
        );
    }

    /// The spec requires implementations to ignore the reserved fields of the
    /// fences; riscv-tests' `fence_i` checks this with `.word 0xffff970f`.
    #[test]
    fn reserved_fields_of_fence_instructions_are_ignored() {
        assert_eq!(decode(0xffff_970f), Ok(Instruction::FenceI)); // rd, rs1, imm all set
        assert_eq!(decode(0xffff_800f), Ok(Instruction::Fence));
    }

    #[test]
    fn rejects_illegal_encodings() {
        let illegal = [
            0x0000_0000,                                 // all zeros
            0xffff_ffff,                                 // all ones
            t::i_type(0, 1, 0b011, 2, 0x03),             // ld (RV64 only)
            t::i_type(0, 1, 0b110, 2, 0x03),             // lwu (RV64 only)
            t::s_type(0, 1, 2, 0b011, 0x23),             // sd (RV64 only)
            t::b_type(8, 1, 2, 0b010, 0x63),             // reserved branch funct3
            t::i_type(0, 1, 0b001, 2, 0x67),             // jalr with funct3 != 0
            t::r_type(0b000_0001, 3, 2, 0, 1, 0x33),     // mul (M extension)
            t::r_type(0b000_0001, 3, 2, 0b001, 1, 0x13), // slli with funct7 != 0
            t::r_type(0b010_0000, 3, 2, 0b001, 1, 0x13), // "sra-left" shift
            t::r_type(0b010_0000, 3, 2, 0b111, 1, 0x33), // funct7 0x20 on AND
            t::i_type(0, 0, 0b010, 0, 0x0f),             // reserved MISC-MEM funct3
            t::i_type(0, 0, 0b111, 0, 0x0f),             // reserved MISC-MEM funct3
            0x3004_7073,                                 // csrrci (Zicsr)
            0x0020_0073,                                 // uret-like SYSTEM encoding
            0x1050_0073,                                 // wfi
        ];
        for word in illegal {
            assert_eq!(
                decode(word),
                Err(Error::IllegalInstruction { word }),
                "word {word:#010x}"
            );
        }
    }
}
