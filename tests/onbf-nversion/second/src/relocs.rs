//! RELOCS (ONBF §6.1, "RELR-style: an address word followed by bitmap words that cover the next
//! 63 slots"; errata P5, and P7's "greedy SHT_RELR encoding"): the `relocs` stage of
//! `VERDICT.md` §4.8. Errata A24 (owner item 400) fills what ONBF does not state: the words are
//! le64; bit 0 tells an address (clear) from a bitmap (set); "greedy" (P7) means no empty bitmap
//! and no address word where a bitmap could have reached, after an address or a bitmap alike; and
//! every slot lies in a writable SEGMENT's file-backed bytes.

use crate::Refusal;
use crate::container::{Image, flag, kind};
use crate::sha2::Sha256;

/// Slots a bitmap word covers.
const BITS: u64 = 63;
const WORD: u64 = 8;

fn rule(ok: bool, r: &'static str) -> Result<(), Refusal> {
    if ok { Ok(()) } else { Err(Refusal(r)) }
}

/// What a RELOCS section relocates: how many slots, and SHA-256 over every slot RVA as le64, in
/// order (VERDICT.md §4.8).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Slots {
    pub(crate) count: u64,
    pub(crate) sha256: [u8; 32],
}

/// Takes the slots one at a time as they are decoded: R4 and R6 are checked on each, and nothing
/// is kept but the count and the hash, so the work is linear in the content and its memory is
/// fixed (the review of TASKS item 164, R164-9).
struct Walker {
    /// The writable segments' file-backed bytes, `[start, end)`, ascending and disjoint (T2).
    writable: Vec<(u64, u64)>,
    cursor: usize,
    last: Option<u64>,
    count: u64,
    hash: Sha256,
}

impl Walker {
    fn take(&mut self, slot: u64) -> Result<(), Refusal> {
        // R4 (P5): strictly ascending.
        if let Some(last) = self.last {
            rule(slot > last, "R4")?;
        }
        self.last = Some(slot);
        // R6 (§6.1; A24): the slot's eight bytes inside one writable SEGMENT's file-backed bytes.
        // Slots ascend, so a segment that ends before this slot does can hold no later one either.
        let end = slot.checked_add(WORD).ok_or(Refusal("R6"))?;
        while self
            .writable
            .get(self.cursor)
            .is_some_and(|&(_, limit)| limit < end)
        {
            self.cursor = self.cursor.saturating_add(1);
        }
        let inside = self
            .writable
            .get(self.cursor)
            .is_some_and(|&(start, limit)| slot >= start && end <= limit);
        rule(inside, "R6")?;
        self.count = self.count.saturating_add(1);
        self.hash.update(&slot.to_le_bytes());
        Ok(())
    }
}

/// The slots `content` relocates, checked against `image`'s segments.
pub(crate) fn slots(content: &[u8], image: &Image) -> Result<Slots, Refusal> {
    // R1
    rule((content.len() as u64).is_multiple_of(WORD), "R1")?;
    // R6 (A24, owner item 400): the file-backed bytes, `[mem_offset, mem_offset + content_size)`,
    // as A4 reads `entry`; never the zero-filled tail up to `mem_size`.
    let writable = image
        .sections
        .iter()
        .filter(|s| s.kind == kind::SEGMENT && s.has(flag::WRITE))
        .map(|s| (s.mem_offset, s.mem_offset.saturating_add(s.content_size)))
        .collect();
    let mut walk = Walker {
        writable,
        cursor: 0,
        last: None,
        count: 0,
        hash: Sha256::new(),
    };
    // The running base: where the next bitmap's bit 1 lands. `None` before the first address.
    let mut base: Option<u64> = None;
    for chunk in content.as_chunks::<8>().0 {
        let word = u64::from_le_bytes(*chunk);
        if word & 1 == 0 {
            // An address word (R2, R3).
            rule(word.is_multiple_of(WORD), "R3")?;
            if let Some(running) = base {
                // R4, then R5: past every earlier slot, and out of a bitmap's reach, whether the
                // word before was an address or a bitmap (P7, as ruled for TASKS item 191's Q2).
                // R4 is named first, so a slot that goes back is never reported as only not greedy.
                rule(word >= running, "R4")?;
                let reach = BITS
                    .checked_mul(WORD)
                    .and_then(|r| running.checked_add(r))
                    .ok_or(Refusal("R3"))?;
                rule(word >= reach, "R5")?;
            }
            walk.take(word)?;
            base = Some(word.checked_add(WORD).ok_or(Refusal("R3"))?);
        } else {
            // A bitmap word (R2, R5).
            let running = base.ok_or(Refusal("R2"))?;
            rule(word != 1, "R5")?;
            // Bit k (1–63) is the slot k − 1 words past the base.
            for (slot, k) in (1..=BITS).enumerate() {
                if word >> k & 1 == 1 {
                    let offset = (slot as u64).checked_mul(WORD).ok_or(Refusal("R3"))?;
                    walk.take(running.checked_add(offset).ok_or(Refusal("R3"))?)?;
                }
            }
            base = Some(
                BITS.checked_mul(WORD)
                    .and_then(|r| running.checked_add(r))
                    .ok_or(Refusal("R3"))?,
            );
        }
    }
    Ok(Slots {
        count: walk.count,
        sha256: walk.hash.finish(),
    })
}
