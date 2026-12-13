//! Random-access memory.

use std::ops::Range;

use crate::bus::{Device, Width};
use crate::error::{Error, Result};

/// A zero-initialised block of little-endian read/write memory.
///
/// Misaligned accesses are allowed and behave as plain byte accesses.
#[derive(Debug, Clone)]
pub struct Ram {
    bytes: Vec<u8>,
}

impl Ram {
    /// Creates `size` bytes of zeroed memory.
    #[must_use]
    pub fn new(size: u32) -> Self {
        Self {
            bytes: vec![0; size as usize],
        }
    }

    /// Byte range of the access, or an error if it leaves the memory.
    fn span(&self, offset: u32, width: Width) -> Result<Range<usize>> {
        let start = offset as usize;
        let end = start
            .checked_add(width.bytes())
            .ok_or(Error::Unmapped { addr: offset })?;
        if end > self.bytes.len() {
            return Err(Error::Unmapped { addr: offset });
        }
        Ok(start..end)
    }
}

impl Device for Ram {
    fn size(&self) -> u32 {
        // The length always comes from a `u32` in `Ram::new`.
        u32::try_from(self.bytes.len()).unwrap_or(u32::MAX)
    }

    fn read(&mut self, offset: u32, width: Width) -> Result<u32> {
        let range = self.span(offset, width)?;
        let slice = self
            .bytes
            .get(range)
            .ok_or(Error::Unmapped { addr: offset })?;
        Ok(slice
            .iter()
            .rev()
            .fold(0u32, |acc, &b| (acc << 8) | u32::from(b)))
    }

    fn write(&mut self, offset: u32, width: Width, value: u32) -> Result<()> {
        let range = self.span(offset, width)?;
        let len = range.len();
        let dst = self
            .bytes
            .get_mut(range)
            .ok_or(Error::Unmapped { addr: offset })?;
        let le = value.to_le_bytes();
        dst.copy_from_slice(le.get(..len).ok_or(Error::Unmapped { addr: offset })?);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starts_zeroed_and_reports_its_size() {
        let mut ram = Ram::new(16);
        assert_eq!(ram.size(), 16);
        assert_eq!(ram.read(0, Width::Word), Ok(0));
        assert_eq!(ram.read(12, Width::Word), Ok(0));
    }

    #[test]
    fn is_little_endian() -> Result<()> {
        let mut ram = Ram::new(16);
        ram.write(0, Width::Word, 0x1122_3344)?;
        assert_eq!(ram.read(0, Width::Byte)?, 0x44);
        assert_eq!(ram.read(1, Width::Byte)?, 0x33);
        assert_eq!(ram.read(2, Width::Half)?, 0x1122);
        assert_eq!(ram.read(0, Width::Half)?, 0x3344);
        Ok(())
    }

    #[test]
    fn partial_writes_only_touch_their_bytes() -> Result<()> {
        let mut ram = Ram::new(16);
        ram.write(0, Width::Word, 0xffff_ffff)?;
        ram.write(1, Width::Byte, 0)?;
        assert_eq!(ram.read(0, Width::Word)?, 0xffff_00ff);
        ram.write(2, Width::Half, 0x1234)?;
        assert_eq!(ram.read(0, Width::Word)?, 0x1234_00ff);
        Ok(())
    }

    #[test]
    fn write_ignores_bits_above_the_access_width() -> Result<()> {
        let mut ram = Ram::new(16);
        ram.write(0, Width::Byte, 0x1234_56ab)?;
        assert_eq!(ram.read(0, Width::Word)?, 0xab);
        Ok(())
    }

    #[test]
    fn misaligned_accesses_work() -> Result<()> {
        let mut ram = Ram::new(16);
        ram.write(1, Width::Word, 0xdead_beef)?;
        assert_eq!(ram.read(1, Width::Word)?, 0xdead_beef);
        assert_eq!(ram.read(0, Width::Byte)?, 0);
        assert_eq!(ram.read(5, Width::Byte)?, 0);
        Ok(())
    }

    #[test]
    fn out_of_range_accesses_fail_without_side_effects() -> Result<()> {
        let mut ram = Ram::new(4);
        assert_eq!(ram.read(4, Width::Byte), Err(Error::Unmapped { addr: 4 }));
        assert_eq!(ram.read(3, Width::Half), Err(Error::Unmapped { addr: 3 }));
        assert_eq!(
            ram.write(2, Width::Word, u32::MAX),
            Err(Error::Unmapped { addr: 2 })
        );
        assert_eq!(ram.read(0, Width::Word)?, 0);
        assert_eq!(
            ram.read(u32::MAX, Width::Word),
            Err(Error::Unmapped { addr: u32::MAX })
        );
        Ok(())
    }
}
