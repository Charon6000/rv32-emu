//! # rv32-emu
//!
//! A small, readable RISC-V **RV32I** emulator.
//!
//! The crate is split into independent modules:
//!
//! - [`decode`] turns a 32-bit instruction word into a structured instruction,
//! - [`cpu`] holds the architectural state (registers, PC) and executes instructions,
//! - [`bus`] defines the [`bus::Memory`] interface the CPU uses, the
//!   [`bus::Device`] trait for peripherals, and the [`bus::Bus`] that maps
//!   devices into the address space,
//! - [`devices`] contains the memory-mapped peripherals (RAM and UART),
//! - [`elf`] will load ELF executables into memory,
//! - [`error`] defines the error type shared by all of the above.
//!
//! The decoder, CPU, bus and devices are implemented; the ELF loader and
//! the CLI are still to come, see the roadmap in the README.

pub mod bus;
pub mod cpu;
pub mod decode;
pub mod devices;
pub mod elf;
pub mod error;

#[cfg(test)]
mod testutil;

pub use error::{Error, Result};
