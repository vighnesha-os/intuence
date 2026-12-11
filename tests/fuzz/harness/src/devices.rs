//! What the device targets share (TASKS item 153, the device parsers): their reader of the
//! fuzzer's bytes, which gives fields in little-endian order and zeros once the input runs out,
//! so every input is a whole one and a field's place in it never moves (a fixed layout keeps the
//! seeds and the planted controls' inputs simple to write); and the check that the committed
//! seeds are what `examples/seeds_devices.rs` writes.

/// Where the next field starts in the fuzzer's bytes.
pub struct Cursor<'a> {
    data: &'a [u8],
    at: usize,
}

impl<'a> Cursor<'a> {
    pub fn new(data: &'a [u8]) -> Self {
        Self { data, at: 0 }
    }

    /// The next `N` bytes, with zeros past the input's end.
    pub fn bytes<const N: usize>(&mut self) -> [u8; N] {
        let mut out = [0u8; N];
        let rest = self.data.get(self.at..).unwrap_or(&[]);
        let n = rest.len().min(N);
        out[..n].copy_from_slice(&rest[..n]);
        self.at = self.at.saturating_add(N);
        out
    }

    pub fn u8(&mut self) -> u8 {
        self.bytes::<1>()[0]
    }

    pub fn u16(&mut self) -> u16 {
        u16::from_le_bytes(self.bytes())
    }

    pub fn u32(&mut self) -> u32 {
        u32::from_le_bytes(self.bytes())
    }

    pub fn u64(&mut self) -> u64 {
        u64::from_le_bytes(self.bytes())
    }

    /// Whether every byte of the input has been read.
    pub fn is_empty(&self) -> bool {
        self.at >= self.data.len()
    }

    /// The bytes not yet read, and the cursor at the end.
    pub fn rest(&mut self) -> &'a [u8] {
        let rest = self.data.get(self.at..).unwrap_or(&[]);
        self.at = self.data.len();
        rest
    }
}

/// The little-endian `u16`, `u32` or `u64` at `at` of `bytes`, with zeros past their end.
pub fn le(bytes: &[u8], at: usize, n: usize) -> u64 {
    (0..n).fold(0, |v, k| {
        let b = at
            .checked_add(k)
            .and_then(|i| bytes.get(i))
            .copied()
            .unwrap_or(0);
        v | (u64::from(b) << (8 * k))
    })
}

/// Asserts that `<seeds>/<target>/` holds exactly `seeds`, as `seed-NN`.
#[cfg(test)]
pub fn check_seeds(target: &str, seeds: &[Vec<u8>]) {
    let dir = crate::seeds_dir().join(target);
    let mut names: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    let expected: Vec<String> = (0..seeds.len()).map(|n| format!("seed-{n:02}")).collect();
    assert_eq!(
        names, expected,
        "{target}: run the example that writes it, seeds_devices or seeds_network"
    );
    for (name, seed) in expected.iter().zip(seeds) {
        assert_eq!(
            &std::fs::read(dir.join(name)).unwrap(),
            seed,
            "{target}/{name}: run the example that writes it, seeds_devices or seeds_network"
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fields_are_little_endian_and_zero_past_the_end() {
        let mut c = Cursor::new(&[1, 2, 3, 4, 5]);
        assert_eq!(c.u16(), 0x0201);
        assert!(!c.is_empty());
        assert_eq!(c.u32(), 0x0005_0403);
        assert!(c.is_empty());
        assert_eq!(c.u64(), 0);
        assert_eq!(c.rest(), &[] as &[u8]);
        assert_eq!(le(&[0xAA, 0xBB], 0, 2), 0xBBAA);
        assert_eq!(le(&[0xAA, 0xBB], 1, 4), 0xBB);
        assert_eq!(le(&[0xAA], usize::MAX, 2), 0);
    }
}
