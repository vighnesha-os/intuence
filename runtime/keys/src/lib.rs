//! Keyboard layouts above the kernel (CLAUDE.md §51 input methods, §56 keyboards; ADR-0022 I3;
//! TASKS item 289, K1). The kernel gives a program each key as its usage on the HID keyboard and
//! keypad page (page 0x07) with the modifier keys held, and never a character: what a key types
//! depends on the layout, which is chosen here, above the kernel.
//!
//! One layout so far, US English, the one the kernel's decoder carried before ADR-0022 moved it
//! out. The usage numbers are from the USB HID Usage Tables 1.7, §10 (USB-IF, 2026-01-27), used as
//! reasonably necessary to implement them (owner item 510).
//!
//! A plain library: no SDK interface, no `alloc`, no `unsafe`, no dependency, and nothing here
//! depends on the kernel.
#![cfg_attr(not(test), no_std)]
#![cfg_attr(
    not(test),
    deny(
        clippy::panic,
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::indexing_slicing,
        clippy::unreachable
    )
)]
#![forbid(unsafe_code)]

/// The modifiers byte of an event (ADR-0022 I3): bit n is held when the key of usage `0xE0 + n` is
/// down. Left Control.
pub const LEFT_CTRL: u8 = 1 << 0;
/// Left Shift.
pub const LEFT_SHIFT: u8 = 1 << 1;
/// Left Alt.
pub const LEFT_ALT: u8 = 1 << 2;
/// Left GUI.
pub const LEFT_GUI: u8 = 1 << 3;
/// Right Control.
pub const RIGHT_CTRL: u8 = 1 << 4;
/// Right Shift.
pub const RIGHT_SHIFT: u8 = 1 << 5;
/// Right Alt.
pub const RIGHT_ALT: u8 = 1 << 6;
/// Right GUI.
pub const RIGHT_GUI: u8 = 1 << 7;

/// Either Control key.
pub const CTRL: u8 = LEFT_CTRL | RIGHT_CTRL;
/// Either Shift key.
pub const SHIFT: u8 = LEFT_SHIFT | RIGHT_SHIFT;
/// Either Alt key.
pub const ALT: u8 = LEFT_ALT | RIGHT_ALT;

/// The character the key of `usage` (page 0x07) types when pressed under `modifiers` on the US
/// layout, with Caps Lock on or off; `None` if it types nothing: a modifier, a function or
/// navigation key, a key of the keypad other than Enter and `/`, or any key with Control or Alt
/// held.
///
/// Letters are capitals when Shift or Caps Lock is on but not both. Digits and symbols take their
/// shifted form with Shift alone; Caps Lock leaves them.
pub fn to_char(usage: u16, modifiers: u8, caps_lock: bool) -> Option<char> {
    if modifiers & (CTRL | ALT) != 0 {
        return None;
    }
    let shift = modifiers & SHIFT != 0;
    if let Some(n) = usage.checked_sub(0x04).filter(|n| *n < 26) {
        let lower = char::from(b'a'.checked_add(u8::try_from(n).ok()?)?);
        return Some(if shift ^ caps_lock {
            lower.to_ascii_uppercase()
        } else {
            lower
        });
    }
    let (base, shifted) = match usage {
        0x1E => ('1', '!'),
        0x1F => ('2', '@'),
        0x20 => ('3', '#'),
        0x21 => ('4', '$'),
        0x22 => ('5', '%'),
        0x23 => ('6', '^'),
        0x24 => ('7', '&'),
        0x25 => ('8', '*'),
        0x26 => ('9', '('),
        0x27 => ('0', ')'),
        0x2D => ('-', '_'),
        0x2E => ('=', '+'),
        0x2F => ('[', '{'),
        0x30 => (']', '}'),
        0x31 => ('\\', '|'),
        0x33 => (';', ':'),
        0x34 => ('\'', '"'),
        0x35 => ('`', '~'),
        0x36 => (',', '<'),
        0x37 => ('.', '>'),
        0x38 => ('/', '?'),
        // Enter, Tab and Space, and the keypad's Enter and `/`, are the same under Shift.
        0x28 | 0x58 => ('\n', '\n'),
        0x2B => ('\t', '\t'),
        0x2C => (' ', ' '),
        0x54 => ('/', '/'),
        _ => return None,
    };
    Some(if shift { shifted } else { base })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn typed(usages: &[u16], modifiers: u8, caps_lock: bool) -> String {
        usages
            .iter()
            .filter_map(|u| to_char(*u, modifiers, caps_lock))
            .collect()
    }

    #[test]
    fn every_letter_in_order() {
        let all: Vec<u16> = (0x04..=0x1D).collect();
        assert_eq!(typed(&all, 0, false), "abcdefghijklmnopqrstuvwxyz");
        assert_eq!(typed(&all, LEFT_SHIFT, false), "ABCDEFGHIJKLMNOPQRSTUVWXYZ");
        assert_eq!(typed(&all, 0, true), "ABCDEFGHIJKLMNOPQRSTUVWXYZ");
        assert_eq!(typed(&all, RIGHT_SHIFT, true), "abcdefghijklmnopqrstuvwxyz");
    }

    #[test]
    fn digits_and_symbols_follow_shift_not_caps_lock() {
        let row: Vec<u16> = (0x1E..=0x27)
            .chain(0x2D..=0x31)
            .chain(0x33..=0x38)
            .collect();
        assert_eq!(typed(&row, 0, false), "1234567890-=[]\\;'`,./");
        assert_eq!(typed(&row, 0, true), "1234567890-=[]\\;'`,./");
        assert_eq!(typed(&row, LEFT_SHIFT, false), "!@#$%^&*()_+{}|:\"~<>?");
        assert_eq!(typed(&row, RIGHT_SHIFT, true), "!@#$%^&*()_+{}|:\"~<>?");
    }

    #[test]
    fn whitespace_and_the_keypads_enter_and_slash() {
        for modifiers in [0, LEFT_SHIFT] {
            assert_eq!(
                typed(&[0x28, 0x2B, 0x2C, 0x58, 0x54], modifiers, false),
                "\n\t \n/"
            );
        }
    }

    #[test]
    fn control_or_alt_types_nothing() {
        for modifiers in [
            LEFT_CTRL,
            RIGHT_CTRL,
            LEFT_ALT,
            RIGHT_ALT,
            LEFT_CTRL | LEFT_SHIFT,
        ] {
            for usage in 0..=0xFF {
                assert_eq!(to_char(usage, modifiers, false), None, "{usage:#x}");
            }
        }
    }

    #[test]
    fn gui_alone_changes_nothing() {
        assert_eq!(typed(&[0x04, 0x1E], LEFT_GUI | RIGHT_GUI, false), "a1");
    }

    #[test]
    fn keys_that_type_nothing() {
        // Escape, Backspace, Caps Lock, F1 to F12, Print Screen to Up, Num Lock, the keypad's
        // `*`, `-`, `+`, digits and `.`, the non-US backslash, Application, and the modifiers.
        let none = [0x29, 0x2A, 0x32, 0x39]
            .into_iter()
            .chain(0x3A..=0x53)
            .chain(0x55..=0x57)
            .chain(0x59..=0x65)
            .chain(0xE0..=0xE7)
            .chain([0x00, 0x01, 0x02, 0x03, 0x66, 0xFFFF]);
        for usage in none {
            for modifiers in [0, LEFT_SHIFT] {
                assert_eq!(to_char(usage, modifiers, false), None, "{usage:#x}");
            }
        }
    }
}
