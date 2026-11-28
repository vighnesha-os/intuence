//! Checked reads from untrusted bytes: every offset is added with overflow checks and every
//! range is taken with `get`, so a read past the end is a refusal, never a panic.

use crate::Refusal;

/// `b[off .. off + len]`, or a refusal under `rule`.
pub(crate) fn range<'a>(
    b: &'a [u8],
    off: u64,
    len: u64,
    rule: &'static str,
) -> Result<&'a [u8], Refusal> {
    let start = usize::try_from(off).map_err(|_| Refusal(rule))?;
    let len = usize::try_from(len).map_err(|_| Refusal(rule))?;
    let end = start.checked_add(len).ok_or(Refusal(rule))?;
    b.get(start..end).ok_or(Refusal(rule))
}

/// A fixed-size little-endian field at `off`.
fn field<const N: usize>(b: &[u8], off: usize, rule: &'static str) -> Result<[u8; N], Refusal> {
    let end = off.checked_add(N).ok_or(Refusal(rule))?;
    let s = b.get(off..end).ok_or(Refusal(rule))?;
    <[u8; N]>::try_from(s).map_err(|_| Refusal(rule))
}

pub(crate) fn u8_at(b: &[u8], off: usize, rule: &'static str) -> Result<u8, Refusal> {
    b.get(off).copied().ok_or(Refusal(rule))
}

pub(crate) fn le16(b: &[u8], off: usize, rule: &'static str) -> Result<u16, Refusal> {
    field::<2>(b, off, rule).map(u16::from_le_bytes)
}

pub(crate) fn le32(b: &[u8], off: usize, rule: &'static str) -> Result<u32, Refusal> {
    field::<4>(b, off, rule).map(u32::from_le_bytes)
}

pub(crate) fn le64(b: &[u8], off: usize, rule: &'static str) -> Result<u64, Refusal> {
    field::<8>(b, off, rule).map(u64::from_le_bytes)
}

pub(crate) fn array<const N: usize>(
    b: &[u8],
    off: usize,
    rule: &'static str,
) -> Result<[u8; N], Refusal> {
    field::<N>(b, off, rule)
}

/// `value` rounded up to a multiple of `align`, a power of two; `None` on overflow.
pub(crate) fn align_up(value: u64, align: u64) -> Option<u64> {
    let mask = align.checked_sub(1)?;
    Some(value.checked_add(mask)? & !mask)
}

/// Lowercase hex, two digits a byte; `-` for no bytes (VERDICT.md §3).
pub(crate) fn hex(b: &[u8]) -> String {
    if b.is_empty() {
        return "-".to_owned();
    }
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut s = String::with_capacity(b.len().saturating_mul(2));
    for byte in b {
        for nibble in [byte >> 4, byte & 0x0f] {
            if let Some(d) = DIGITS.get(usize::from(nibble)) {
                s.push(char::from(*d));
            }
        }
    }
    s
}
