//! RELOCS (ONBF §6.1, "RELR-style: an address word followed by bitmap words that cover the next
//! 63 slots"; errata P5, and P7's "greedy SHT_RELR encoding"): the `relocs` stage of
//! `VERDICT.md` §4.6. Reading A24 fills what ONBF does not state: the words are le64; bit 0
//! tells an address (clear) from a bitmap (set); and "greedy" means no empty bitmap and no address
//! word where a bitmap could have reached.

use crate::Refusal;
use crate::container::{Image, flag, kind};

/// Slots a bitmap word covers.
const BITS: u64 = 63;
const WORD: u64 = 8;

fn rule(ok: bool, r: &'static str) -> Result<(), Refusal> {
    if ok { Ok(()) } else { Err(Refusal(r)) }
}

/// The slots `content` relocates, in ascending order, checked against `image`'s segments.
pub(crate) fn slots(content: &[u8], image: &Image) -> Result<Vec<u64>, Refusal> {
    // R1
    rule((content.len() as u64).is_multiple_of(WORD), "R1")?;
    let mut slots: Vec<u64> = Vec::new();
    // The running base: where the next bitmap's bit 1 lands. `None` before the first address.
    let mut base: Option<u64> = None;
    for chunk in content.as_chunks::<8>().0 {
        let word = u64::from_le_bytes(*chunk);
        if word & 1 == 0 {
            // An address word (R2, R3).
            rule(word.is_multiple_of(WORD), "R3")?;
            if let Some(running) = base {
                // R4 and R5: past every earlier slot, and out of a bitmap's reach.
                let reach = BITS
                    .checked_mul(WORD)
                    .and_then(|r| running.checked_add(r))
                    .ok_or(Refusal("R3"))?;
                rule(word >= reach, "R5")?;
            }
            slots.push(word);
            base = Some(word.checked_add(WORD).ok_or(Refusal("R3"))?);
        } else {
            // A bitmap word (R2, R5).
            let running = base.ok_or(Refusal("R2"))?;
            rule(word != 1, "R5")?;
            // Bit k (1–63) is the slot k − 1 words past the base.
            for (slot, k) in (1..=BITS).enumerate() {
                if word >> k & 1 == 1 {
                    let offset = (slot as u64).checked_mul(WORD).ok_or(Refusal("R3"))?;
                    slots.push(running.checked_add(offset).ok_or(Refusal("R3"))?);
                }
            }
            base = Some(
                BITS.checked_mul(WORD)
                    .and_then(|r| running.checked_add(r))
                    .ok_or(Refusal("R3"))?,
            );
        }
    }
    // R4: strictly ascending (follows from R2 and R5, checked here as stated).
    rule(slots.windows(2).all(|w| matches!(w, [a, b] if a < b)), "R4")?;
    // R6 (§6.1): every slot's eight bytes inside one writable SEGMENT.
    for slot in &slots {
        let end = slot.checked_add(WORD).ok_or(Refusal("R6"))?;
        let inside = image.sections.iter().any(|s| {
            s.kind == kind::SEGMENT
                && s.has(flag::WRITE)
                && *slot >= s.mem_offset
                && s.mem_offset
                    .checked_add(s.mem_size)
                    .is_some_and(|limit| end <= limit)
        });
        rule(inside, "R6")?;
    }
    Ok(slots)
}
