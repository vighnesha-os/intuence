//! The keyboard interrupt's one step (ADR-0022 I5; TASKS item 289, K3): a byte from the i8042
//! controller goes through the set-1 decoder ([`crate::ps2`]) into the keyboard's core
//! ([`crate::keyboard`]). Pure, so the host tests drive it with the bytes a keyboard sends; the
//! interrupt handler calls it under the keyboard's lock.
//!
//! **The resynchronisation (T1).** A prefix byte, `E0` or `E1`, that arrives while the decoder
//! holds part of a key means a byte between keys was lost. It may have been a break, so the record
//! of every key down is forgotten before the byte is fed ([`Keyboard::forget_down`]): a key whose
//! break was lost does not stay down, and Control or Alt left down that way cannot make the
//! secure attention key's chord with a later Delete. Not a trigger: a byte that names no key, such
//! as the bytes some keyboards send around the grey keys under Num Lock (`E0 2A`), since those
//! come between the presses of the chord itself.
//!
//! **Limits, not built.** The controller's error bits (T2) need a published description of its
//! status register, and none was found that the project may use: the second port stays disabled,
//! and a byte that arrives with an error is decoded like any other. A keyboard's own self-test
//! result after it is plugged in again (T3) is, under translation, a byte the decoder cannot tell
//! from Left Shift's break. A whole break byte lost with nothing after it inside a key is not seen:
//! that key stays down until its next break.

use crate::keyboard::{Keyboard, Write};
use crate::ps2::Decoder;

/// The prefix bytes of set 1.
const PREFIXES: [u8; 2] = [0xE0, 0xE1];

/// Feeds `byte`, which arrived at `time` microseconds: what the core did with the key it completed,
/// if it completed one.
pub fn write_byte<const CAP: usize>(
    decoder: &mut Decoder,
    keyboard: &mut Keyboard<CAP>,
    byte: u8,
    time: u64,
) -> Option<Write> {
    if PREFIXES.contains(&byte) && !decoder.at_rest() {
        keyboard.forget_down();
    }
    let event = decoder.feed(byte)?;
    Some(keyboard.write_key(event.key.usage(), event.pressed, time))
}

#[cfg(test)]
mod tests;
