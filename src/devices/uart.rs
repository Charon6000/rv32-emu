//! A minimal memory-mapped UART (transmit only).
//!
//! ## Registers
//!
//! | Offset | Name     | Access | Meaning                                       |
//! |--------|----------|--------|-----------------------------------------------|
//! | `0x0`  | `TX`     | write  | the low byte is sent to the output            |
//! | `0x4`  | `STATUS` | read   | bit 0 = transmitter ready (always 1 here)     |
//!
//! Reading `TX` returns 0 and writing `STATUS` is ignored. Any other offset
//! is unmapped. Firmware may poll `STATUS` before each write; since the
//! emulated transmitter is infinitely fast, it is always ready.

use std::cell::RefCell;
use std::io::{self, Write};
use std::rc::Rc;

use crate::bus::{Device, Width};
use crate::error::{Error, Result};

/// Offset of the transmit register.
pub const REG_TX: u32 = 0x0;
/// Offset of the status register.
pub const REG_STATUS: u32 = 0x4;
/// `STATUS` bit 0: the transmitter can accept a byte.
pub const STATUS_TX_READY: u32 = 1;

/// A transmit-only UART that forwards every byte to a [`Write`] sink.
pub struct Uart {
    out: Box<dyn Write>,
}

impl Uart {
    /// Creates a UART that writes to `out`.
    #[must_use]
    pub fn new(out: Box<dyn Write>) -> Self {
        Self { out }
    }

    /// Creates a UART connected to the process's standard output.
    #[must_use]
    pub fn stdout() -> Self {
        Self::new(Box::new(io::stdout()))
    }
}

impl Device for Uart {
    fn size(&self) -> u32 {
        8
    }

    fn read(&mut self, offset: u32, _width: Width) -> Result<u32> {
        match offset {
            REG_TX => Ok(0),
            REG_STATUS => Ok(STATUS_TX_READY),
            _ => Err(Error::Unmapped { addr: offset }),
        }
    }

    fn write(&mut self, offset: u32, _width: Width, value: u32) -> Result<()> {
        match offset {
            REG_TX => {
                // Flush after every byte so output shows up immediately,
                // even if the firmware later hangs.
                let byte = [(value & 0xff) as u8];
                self.out
                    .write_all(&byte)
                    .and_then(|()| self.out.flush())
                    .map_err(|e| Error::Io(e.kind()))
            }
            REG_STATUS => Ok(()),
            _ => Err(Error::Unmapped { addr: offset }),
        }
    }
}

/// A cloneable in-memory output buffer.
///
/// Because the bus takes ownership of the [`Uart`], keep a clone of a
/// `SharedBuffer` to read back what the firmware printed (useful in tests).
#[derive(Debug, Clone, Default)]
pub struct SharedBuffer(Rc<RefCell<Vec<u8>>>);

impl SharedBuffer {
    /// Creates an empty buffer.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns a copy of everything written so far.
    #[must_use]
    pub fn contents(&self) -> Vec<u8> {
        self.0.try_borrow().map(|b| b.clone()).unwrap_or_default()
    }
}

impl Write for SharedBuffer {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let mut inner = self
            .0
            .try_borrow_mut()
            .map_err(|_| io::Error::other("buffer is already borrowed"))?;
        inner.extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn uart() -> (Uart, SharedBuffer) {
        let out = SharedBuffer::new();
        (Uart::new(Box::new(out.clone())), out)
    }

    #[test]
    fn tx_writes_send_bytes_in_order() -> Result<()> {
        let (mut uart, out) = uart();
        for b in b"hi!" {
            uart.write(REG_TX, Width::Byte, u32::from(*b))?;
        }
        assert_eq!(out.contents(), b"hi!");
        Ok(())
    }

    #[test]
    fn only_the_low_byte_is_sent() -> Result<()> {
        let (mut uart, out) = uart();
        uart.write(REG_TX, Width::Word, 0xabcd_ef41)?;
        assert_eq!(out.contents(), [0x41]);
        Ok(())
    }

    #[test]
    fn status_reports_ready() {
        let (mut uart, _) = uart();
        assert_eq!(uart.read(REG_STATUS, Width::Word), Ok(STATUS_TX_READY));
        assert_eq!(uart.read(REG_TX, Width::Byte), Ok(0));
    }

    #[test]
    fn writing_status_is_ignored() -> Result<()> {
        let (mut uart, out) = uart();
        uart.write(REG_STATUS, Width::Word, 0x41)?;
        assert!(out.contents().is_empty());
        Ok(())
    }

    #[test]
    fn unknown_offsets_are_unmapped() {
        let (mut uart, _) = uart();
        for offset in [1, 2, 3, 5, 6, 7] {
            assert_eq!(
                uart.read(offset, Width::Byte),
                Err(Error::Unmapped { addr: offset })
            );
            assert_eq!(
                uart.write(offset, Width::Byte, 0),
                Err(Error::Unmapped { addr: offset })
            );
        }
    }

    /// A sink that always fails, like a closed pipe.
    struct Broken;

    impl Write for Broken {
        fn write(&mut self, _: &[u8]) -> io::Result<usize> {
            Err(io::ErrorKind::BrokenPipe.into())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn output_failures_become_io_errors() {
        let mut uart = Uart::new(Box::new(Broken));
        assert_eq!(
            uart.write(REG_TX, Width::Byte, 1),
            Err(Error::Io(io::ErrorKind::BrokenPipe))
        );
    }
}
