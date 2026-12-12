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
}

/// Convenience alias used throughout the crate.
pub type Result<T> = std::result::Result<T, Error>;
