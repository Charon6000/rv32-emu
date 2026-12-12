//! Error type shared across the emulator.

use thiserror::Error;

/// Everything that can go wrong while emulating a program.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum Error {
    /// A load, store or fetch touched an address that no device handles.
    #[error("unmapped memory access at {addr:#010x}")]
    Unmapped {
        /// The faulting address.
        addr: u32,
    },

    /// The instruction word does not encode a supported RV32I instruction.
    #[error("illegal instruction {word:#010x}")]
    IllegalInstruction {
        /// The raw 32-bit instruction word.
        word: u32,
    },

    /// The program counter (or a jump/branch target) is not 4-byte aligned.
    ///
    /// Without the C extension every instruction must sit on a 4-byte boundary.
    #[error("instruction address misaligned: {addr:#010x}")]
    MisalignedPc {
        /// The offending address.
        addr: u32,
    },
}

/// Convenience alias used throughout the crate.
pub type Result<T> = std::result::Result<T, Error>;
