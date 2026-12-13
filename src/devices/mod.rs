//! Memory-mapped peripherals.
//!
//! Every peripheral implements [`crate::bus::Device`] and is mapped into the
//! address space with [`crate::bus::Bus::map`].
//!
//! - [`Ram`]: plain read/write memory,
//! - [`Uart`]: a minimal serial transmitter that firmware uses to print.

pub mod ram;
pub mod uart;

pub use ram::Ram;
pub use uart::{SharedBuffer, Uart};
