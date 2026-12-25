//! The Expander card's group register (Mini spec R2).
//!
//! A 40175 latch loaded from BUS0-3 and cleared by /CLEAR. Its four outputs are the
//! group lines 01, 02, 04 and 08, and "00" is active while all are low. INP reads the
//! register back on BUS0-3; BUS4-7 are not driven, so they float to the opcode the
//! CPU last fetched.

/// The register.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct GroupReg(u8);

impl GroupReg {
    /// /CLEAR: back to group 0.
    pub(crate) fn reset(&mut self) {
        self.0 = 0;
    }

    /// `OUT`: the low four bits are kept.
    pub(crate) fn write(&mut self, v: u8) {
        self.0 = v & 0x0F;
    }

    /// The register value, which is also the mask of selected groups.
    pub(crate) fn value(self) -> u8 {
        self.0
    }

    /// `INP`: BUS0-3 from the register, BUS4-7 from `floating`.
    pub(crate) fn read(self, floating: u8) -> u8 {
        (floating & 0xF0) | self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_four_bits_and_clears() {
        let mut g = GroupReg::default();
        g.write(0xF6);
        assert_eq!(g.value(), 6);
        g.reset();
        assert_eq!(g.value(), 0);
    }

    #[test]
    fn readback_merges_floating_high_nibble() {
        let mut g = GroupReg::default();
        g.write(0x04);
        assert_eq!(g.read(0x6D), 0x64);
    }
}
