//! # rv32-emu
//!
//! A small, readable RISC-V **RV32I** emulator.
//!
//! The crate is split into independent modules:
//!
//! - [`decode`] turns a 32-bit instruction word into a structured instruction,
//! - [`cpu`] holds the architectural state (registers, PC) and executes instructions,
//! - [`bus`] routes memory accesses to devices (RAM, UART, ...),
//! - [`devices`] contains the memory-mapped peripherals,
//! - [`elf`] loads ELF executables into memory,
//! - [`error`] defines the error type shared by all of the above.
//!
//! Most modules are still stubs; see the roadmap in the README.

pub mod bus;
pub mod cpu;
pub mod decode;
pub mod devices;
pub mod elf;
pub mod error;

pub use error::{Error, Result};
