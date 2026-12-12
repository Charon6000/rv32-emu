//! Instruction decoding (RV32I base integer instruction set).
//!
//! Planned for day 2: the `Instruction` enum and decoders for the
//! R/I/S/B/U/J encoding formats.

/// Extracts the 7-bit major opcode from an instruction word.
#[must_use]
pub fn opcode(word: u32) -> u32 {
    word & 0x7f
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opcode_of_addi_is_op_imm() {
        // addi x1, x0, 1
        let word = 0x0010_0093;
        assert_eq!(opcode(word), 0b001_0011);
    }
}
