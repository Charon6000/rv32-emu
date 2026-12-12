//! The RV32I hart: register file, program counter and execution.

/// Architectural state of a single RV32I hart.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Cpu {
    regs: [u32; 32],
    /// Program counter.
    pub pc: u32,
}

impl Cpu {
    /// Creates a CPU with all registers zeroed and the PC set to `entry`.
    #[must_use]
    pub fn new(entry: u32) -> Self {
        Self {
            regs: [0; 32],
            pc: entry,
        }
    }

    /// Reads register `index`. `x0` always reads as zero.
    #[must_use]
    pub fn reg(&self, index: usize) -> u32 {
        if index == 0 {
            0
        } else {
            self.regs.get(index).copied().unwrap_or(0)
        }
    }

    /// Writes register `index`. Writes to `x0` are ignored.
    pub fn set_reg(&mut self, index: usize, value: u32) {
        if index == 0 {
            return;
        }
        if let Some(slot) = self.regs.get_mut(index) {
            *slot = value;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn x0_is_hardwired_to_zero() {
        let mut cpu = Cpu::new(0x8000_0000);
        cpu.set_reg(0, 0xdead_beef);
        assert_eq!(cpu.reg(0), 0);
    }

    #[test]
    fn registers_hold_values() {
        let mut cpu = Cpu::new(0);
        cpu.set_reg(5, 42);
        assert_eq!(cpu.reg(5), 42);
    }

    #[test]
    fn new_sets_entry_point() {
        assert_eq!(Cpu::new(0x8000_0000).pc, 0x8000_0000);
    }
}
