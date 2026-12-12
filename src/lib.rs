//! # rv32-emu
//!
//! A small, readable RISC-V **RV32I** emulator.
//!
//! The crate is split into independent modules:
//!
//! - [`decode`] turns a 32-bit instruction word into a structured instruction,
//! - [`cpu`] holds the architectural state (registers, PC) and executes instructions,
//! - [`bus`] defines the [`bus::Memory`] interface the CPU uses (the real
//!   address map with RAM and UART is still to come),
//! - [`devices`] will contain the memory-mapped peripherals,
//! - [`elf`] will load ELF executables into memory,
//! - [`error`] defines the error type shared by all of the above.
//!
//! The decoder and the CPU core are implemented; the remaining modules are
//! still stubs, see the roadmap in the README.

pub mod bus;
pub mod cpu;
pub mod decode;
pub mod devices;
pub mod elf;
pub mod error;

#[cfg(test)]
mod testutil;

pub use error::{Error, Result};
