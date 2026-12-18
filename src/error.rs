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

    /// A device cannot be mapped there: it is empty or would extend past the
    /// end of the 32-bit address space.
    #[error("invalid device mapping: base {base:#010x}, size {size:#x}")]
    InvalidMapping {
        /// Requested base address.
        base: u32,
        /// Size of the device in bytes.
        size: u32,
    },

    /// A device cannot be mapped there: it overlaps an already mapped device.
    #[error("device mapping overlaps an existing device: base {base:#010x}, size {size:#x}")]
    MappingOverlap {
        /// Requested base address.
        base: u32,
        /// Size of the device in bytes.
        size: u32,
    },

    /// A host I/O operation failed (for example, the UART's output was closed).
    #[error("I/O error: {0}")]
    Io(std::io::ErrorKind),

    /// The file is not an ELF executable this emulator can run.
    #[error("invalid ELF: {0}")]
    InvalidElf(String),

    /// The program executed an `ecall` with a number the emulator does not implement.
    #[error("unsupported ecall {number} (only exit = 93 is implemented)")]
    UnsupportedEcall {
        /// The value of register `a7` at the time of the call.
        number: u32,
    },
}

/// Convenience alias used throughout the crate.
pub type Result<T> = std::result::Result<T, Error>;
