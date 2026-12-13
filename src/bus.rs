//! The system bus: the CPU's view of memory, and the devices behind it.
//!
//! Two traits meet here:
//!
//! - [`Memory`] is what the **CPU** sees: "load/store `width` bytes at an
//!   absolute 32-bit address".
//! - [`Device`] is what a **peripheral** implements: it only knows offsets
//!   relative to its own base address, never where it is mapped.
//!
//! [`Bus`] connects the two. It owns a set of devices, each mapped at a base
//! address, and implements [`Memory`] by routing every access to the device
//! that contains it.
//!
//! ## Default memory map
//!
//! | Region | Base          | Size   |
//! |--------|---------------|--------|
//! | UART   | `0x1000_0000` | 8 B    |
//! | RAM    | `0x8000_0000` | 16 MiB |

use crate::devices::{Ram, Uart};
use crate::error::{Error, Result};

/// Base address of the UART in the default memory map.
pub const UART_BASE: u32 = 0x1000_0000;
/// Base address of RAM in the default memory map.
pub const RAM_BASE: u32 = 0x8000_0000;
/// Default RAM size (16 MiB).
pub const DEFAULT_RAM_SIZE: u32 = 16 * 1024 * 1024;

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

/// A memory-mapped peripheral.
///
/// All addresses are **offsets from the device's base address**. The bus
/// guarantees that every access it forwards lies entirely inside
/// `0..size()`, so simple devices (like RAM) need no bounds logic beyond
/// their own storage.
///
/// A device that does not implement a register at some offset should return
/// `Error::Unmapped { addr: offset }`; the bus turns that into the absolute
/// address before the error reaches the CPU.
pub trait Device {
    /// Size of the device's address range in bytes (must be non-zero).
    fn size(&self) -> u32;

    /// Reads `width` bytes at `offset`, zero-extended to 32 bits.
    ///
    /// # Errors
    ///
    /// Returns an error if the device has nothing at `offset`.
    fn read(&mut self, offset: u32, width: Width) -> Result<u32>;

    /// Writes the low `width` bytes of `value` at `offset`.
    ///
    /// # Errors
    ///
    /// Returns an error if the device has nothing at `offset`, or the
    /// underlying host operation fails.
    fn write(&mut self, offset: u32, width: Width, value: u32) -> Result<()>;
}

/// A device together with the address range it occupies.
struct Region {
    base: u32,
    size: u32,
    device: Box<dyn Device>,
}

impl Region {
    /// First address past the region, as `u64` so it cannot overflow.
    fn end(&self) -> u64 {
        u64::from(self.base) + u64::from(self.size)
    }

    /// Whether the whole access `addr..addr + width` lies inside the region.
    fn contains(&self, addr: u32, width: Width) -> bool {
        addr >= self.base && u64::from(addr) + width.bytes() as u64 <= self.end()
    }
}

/// Routes CPU memory accesses to memory-mapped devices.
#[derive(Default)]
pub struct Bus {
    regions: Vec<Region>,
}

impl Bus {
    /// Creates a bus with nothing mapped.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Creates a bus with the default memory map: RAM of `ram_size` bytes at
    /// [`RAM_BASE`] and `uart` at [`UART_BASE`].
    ///
    /// # Errors
    ///
    /// Returns an error if `ram_size` is zero or does not fit above
    /// [`RAM_BASE`] in the 32-bit address space.
    pub fn standard(ram_size: u32, uart: Uart) -> Result<Self> {
        let mut bus = Self::new();
        bus.map(UART_BASE, Box::new(uart))?;
        bus.map(RAM_BASE, Box::new(Ram::new(ram_size)))?;
        Ok(bus)
    }

    /// Maps `device` so that it occupies `base..base + device.size()`.
    ///
    /// # Errors
    ///
    /// - [`Error::InvalidMapping`] if the device is empty or its range runs
    ///   past the end of the address space,
    /// - [`Error::MappingOverlap`] if the range intersects a device that is
    ///   already mapped.
    pub fn map(&mut self, base: u32, device: Box<dyn Device>) -> Result<()> {
        let size = device.size();
        let end = u64::from(base) + u64::from(size);
        if size == 0 || end > 1 << 32 {
            return Err(Error::InvalidMapping { base, size });
        }
        let overlaps = self
            .regions
            .iter()
            .any(|r| u64::from(base) < r.end() && u64::from(r.base) < end);
        if overlaps {
            return Err(Error::MappingOverlap { base, size });
        }
        self.regions.push(Region { base, size, device });
        Ok(())
    }

    /// Finds the device that contains the access and runs `f` on it with the
    /// offset inside that device.
    fn with_device<T>(
        &mut self,
        addr: u32,
        width: Width,
        f: impl FnOnce(&mut dyn Device, u32) -> Result<T>,
    ) -> Result<T> {
        let region = self
            .regions
            .iter_mut()
            .find(|r| r.contains(addr, width))
            .ok_or(Error::Unmapped { addr })?;
        let base = region.base;
        f(region.device.as_mut(), addr - base).map_err(|e| match e {
            // Devices only know offsets; report the absolute address.
            Error::Unmapped { addr: offset } => Error::Unmapped {
                addr: base.wrapping_add(offset),
            },
            other => other,
        })
    }
}

impl Memory for Bus {
    fn load(&mut self, addr: u32, width: Width) -> Result<u32> {
        self.with_device(addr, width, |dev, offset| dev.read(offset, width))
    }

    fn store(&mut self, addr: u32, width: Width, value: u32) -> Result<()> {
        self.with_device(addr, width, |dev, offset| dev.write(offset, width, value))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cpu::{Cpu, StepEvent};
    use crate::devices::SharedBuffer;
    use crate::testutil as t;

    #[test]
    fn width_sizes() {
        assert_eq!(Width::Byte.bytes(), 1);
        assert_eq!(Width::Half.bytes(), 2);
        assert_eq!(Width::Word.bytes(), 4);
    }

    fn two_rams() -> Result<Bus> {
        let mut bus = Bus::new();
        bus.map(0x1000, Box::new(Ram::new(0x100)))?;
        bus.map(0x2000, Box::new(Ram::new(0x100)))?;
        Ok(bus)
    }

    #[test]
    fn routes_each_access_to_the_right_device() -> Result<()> {
        let mut bus = two_rams()?;
        bus.store(0x1000, Width::Word, 0x1111_1111)?;
        bus.store(0x2000, Width::Word, 0x2222_2222)?;
        // Same offset in two devices must not alias.
        assert_eq!(bus.load(0x1000, Width::Word)?, 0x1111_1111);
        assert_eq!(bus.load(0x2000, Width::Word)?, 0x2222_2222);
        // The offset handed to the device is relative to its base.
        bus.store(0x20fc, Width::Word, 0xabcd_ef01)?;
        assert_eq!(bus.load(0x20fc, Width::Word)?, 0xabcd_ef01);
        assert_eq!(bus.load(0x1000, Width::Word)?, 0x1111_1111);
        Ok(())
    }

    #[test]
    fn addresses_outside_every_device_are_unmapped() -> Result<()> {
        let mut bus = two_rams()?;
        for addr in [0, 0xfff, 0x1100, 0x1fff, 0x2100, u32::MAX] {
            assert_eq!(
                bus.load(addr, Width::Byte),
                Err(Error::Unmapped { addr }),
                "load {addr:#x}"
            );
            assert_eq!(
                bus.store(addr, Width::Byte, 0),
                Err(Error::Unmapped { addr }),
                "store {addr:#x}"
            );
        }
        Ok(())
    }

    #[test]
    fn accesses_must_fit_entirely_inside_one_device() -> Result<()> {
        let mut bus = two_rams()?;
        // Last byte of the first RAM is fine...
        assert_eq!(bus.load(0x10ff, Width::Byte)?, 0);
        // ...but wider accesses that run off the end are not.
        assert_eq!(
            bus.load(0x10ff, Width::Half),
            Err(Error::Unmapped { addr: 0x10ff })
        );
        assert_eq!(
            bus.store(0x10fd, Width::Word, 1),
            Err(Error::Unmapped { addr: 0x10fd })
        );
        // Nothing may be partially written by a failed store.
        assert_eq!(bus.load(0x10fd, Width::Byte)?, 0);
        assert_eq!(bus.load(0x10fc, Width::Word)?, 0);
        Ok(())
    }

    #[test]
    fn access_straddling_two_adjacent_devices_is_rejected() -> Result<()> {
        let mut bus = Bus::new();
        bus.map(0x1000, Box::new(Ram::new(0x100)))?;
        bus.map(0x1100, Box::new(Ram::new(0x100)))?; // directly adjacent
        assert_eq!(
            bus.load(0x10fe, Width::Word),
            Err(Error::Unmapped { addr: 0x10fe })
        );
        Ok(())
    }

    #[test]
    fn overlapping_mappings_are_rejected() -> Result<()> {
        let mut bus = Bus::new();
        bus.map(0x1000, Box::new(Ram::new(0x100)))?;
        for base in [0x0f01, 0x1000, 0x1080, 0x10ff] {
            assert_eq!(
                bus.map(base, Box::new(Ram::new(0x100))),
                Err(Error::MappingOverlap { base, size: 0x100 }),
                "base {base:#x}"
            );
        }
        // Adjacent on either side is fine.
        bus.map(0x1100, Box::new(Ram::new(0x100)))?;
        bus.map(0x0f00, Box::new(Ram::new(0x100)))?;
        Ok(())
    }

    #[test]
    fn invalid_mappings_are_rejected() {
        let mut bus = Bus::new();
        assert_eq!(
            bus.map(0x1000, Box::new(Ram::new(0))),
            Err(Error::InvalidMapping {
                base: 0x1000,
                size: 0
            })
        );
        // Would end past 2^32.
        assert_eq!(
            bus.map(0xffff_ff00, Box::new(Ram::new(0x200))),
            Err(Error::InvalidMapping {
                base: 0xffff_ff00,
                size: 0x200
            })
        );
    }

    #[test]
    fn a_device_can_end_exactly_at_the_top_of_the_address_space() -> Result<()> {
        let mut bus = Bus::new();
        bus.map(0xffff_ff00, Box::new(Ram::new(0x100)))?;
        bus.store(0xffff_fffc, Width::Word, 7)?;
        assert_eq!(bus.load(0xffff_fffc, Width::Word)?, 7);
        Ok(())
    }

    #[test]
    fn device_errors_report_the_absolute_address() -> Result<()> {
        let mut bus = Bus::standard(0x1000, Uart::new(Box::new(SharedBuffer::new())))?;
        // Offset 2 is not a UART register.
        assert_eq!(
            bus.load(UART_BASE + 2, Width::Byte),
            Err(Error::Unmapped {
                addr: UART_BASE + 2
            })
        );
        Ok(())
    }

    #[test]
    fn standard_map_has_uart_and_ram() -> Result<()> {
        let out = SharedBuffer::new();
        let mut bus = Bus::standard(0x1000, Uart::new(Box::new(out.clone())))?;
        bus.store(UART_BASE, Width::Byte, u32::from(b'A'))?;
        bus.store(RAM_BASE + 0xffc, Width::Word, 99)?;
        assert_eq!(bus.load(RAM_BASE + 0xffc, Width::Word)?, 99);
        assert_eq!(out.contents(), b"A");
        // RAM is only as big as requested.
        assert_eq!(
            bus.load(RAM_BASE + 0x1000, Width::Byte),
            Err(Error::Unmapped {
                addr: RAM_BASE + 0x1000
            })
        );
        Ok(())
    }

    /// End-to-end: machine code in RAM walks a string and prints it through
    /// the UART, using the real CPU, bus, RAM and UART.
    #[test]
    fn program_prints_a_string_through_the_uart() -> Result<()> {
        let out = SharedBuffer::new();
        let mut bus = Bus::standard(0x1000, Uart::new(Box::new(out.clone())))?;

        let program = [
            t::lui(1, UART_BASE), // x1 = UART
            t::lui(3, RAM_BASE),  // x3 = RAM_BASE
            t::addi(3, 3, 0x100), // x3 = &string
            t::lbu(2, 3, 0),      // loop: x2 = *x3
            t::beq(2, 0, 16),     // NUL terminator -> done
            t::sb(2, 1, 0),       // UART.TX = x2
            t::addi(3, 3, 1),     // x3++
            t::jal(0, -16),       // back to the lbu
            t::ECALL,
        ];
        for (i, word) in program.iter().enumerate() {
            bus.store(RAM_BASE + 4 * i as u32, Width::Word, *word)?;
        }
        for (i, byte) in b"Hello, RISC-V!\n\0".iter().enumerate() {
            bus.store(RAM_BASE + 0x100 + i as u32, Width::Byte, u32::from(*byte))?;
        }

        let mut cpu = Cpu::new(RAM_BASE);
        let mut steps = 0;
        while cpu.step(&mut bus)? != StepEvent::Ecall {
            steps += 1;
            assert!(steps < 10_000, "program did not terminate");
        }
        assert_eq!(out.contents(), b"Hello, RISC-V!\n");
        Ok(())
    }
}
