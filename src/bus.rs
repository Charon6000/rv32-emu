//! The memory interface the CPU talks to.
//!
//! The CPU only knows the [`Memory`] trait: "load/store `width` bytes at
//! `addr`". The real system bus (address map, RAM, UART) arrives on day 5 and
//! will simply implement this trait, so the CPU does not have to change.

use crate::error::Result;

/// Size of a memory access.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Width {
    /// 8 bits.
    Byte,
    /// 16 bits.
    Half,
    /// 32 bits.
    Word,
}

impl Width {
    /// Number of bytes accessed.
    #[must_use]
    pub const fn bytes(self) -> usize {
        match self {
            Self::Byte => 1,
            Self::Half => 2,
            Self::Word => 4,
        }
    }
}

/// Byte-addressable, little-endian memory as seen by the CPU.
///
/// Reads take `&mut self` because reading a device register may have side
/// effects (for example popping a byte from a UART receive FIFO).
pub trait Memory {
    /// Loads `width` bytes from `addr`, zero-extended to 32 bits.
    ///
    /// # Errors
    ///
    /// Returns an error if `addr` is not backed by any device.
    fn load(&mut self, addr: u32, width: Width) -> Result<u32>;

    /// Stores the low `width` bytes of `value` at `addr`.
    ///
    /// # Errors
    ///
    /// Returns an error if `addr` is not backed by any device.
    fn store(&mut self, addr: u32, width: Width, value: u32) -> Result<()>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn width_sizes() {
        assert_eq!(Width::Byte.bytes(), 1);
        assert_eq!(Width::Half.bytes(), 2);
        assert_eq!(Width::Word.bytes(), 4);
    }
}
