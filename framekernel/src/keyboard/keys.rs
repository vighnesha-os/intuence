//! A set of keys, one bit for each usage on page 0x07: the records of ADR-0022 I4 and I6 (256
//! bits, since page 0x07's usages fit in a byte).

/// A set of page 0x07's usages. A usage above 0xFF is in no set.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
#[cfg_attr(
    not(test),
    allow(missing_debug_implementations, reason = "KB9: a record of keys down")
)]
pub struct Keys([u64; 4]);

impl Keys {
    pub const EMPTY: Self = Self([0; 4]);

    /// The word and the bit of `usage`.
    fn bit(usage: u16) -> Option<(usize, u64)> {
        let usage = u8::try_from(usage).ok()?;
        Some((usize::from(usage >> 6), 1 << (usage & 63)))
    }

    pub fn contains(&self, usage: u16) -> bool {
        Self::bit(usage)
            .and_then(|(word, bit)| self.0.get(word).map(|w| w & bit != 0))
            .unwrap_or(false)
    }

    pub fn insert(&mut self, usage: u16) {
        if let Some((word, bit)) = Self::bit(usage)
            && let Some(w) = self.0.get_mut(word)
        {
            *w |= bit;
        }
    }

    pub fn remove(&mut self, usage: u16) {
        if let Some((word, bit)) = Self::bit(usage)
            && let Some(w) = self.0.get_mut(word)
        {
            *w &= !bit;
        }
    }

    /// How many keys are in the set.
    pub fn count(&self) -> usize {
        self.0.iter().map(|w| w.count_ones() as usize).sum()
    }

    /// The modifier keys in the set, as ADR-0022 I3's `modifiers` byte: bit n for usage
    /// `0xE0 + n`, which are bits 32 to 39 of the last word.
    pub fn modifiers(&self) -> u8 {
        self.0.get(3).map_or(0, |w| (w >> 32) as u8)
    }
}
