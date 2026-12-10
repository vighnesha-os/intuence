//! The decoder's host tests (ADR-0022, "Tests and controls", K1; TASKS item 289).

use super::*;
extern crate std;
use std::string::String;
use std::vec::Vec;

/// Every key the decoder knows, written a second time and the other way round, usage first, with
/// the bytes of its make code: one byte, or `E0` and one, or Pause's three. A key with a second
/// code (Print Screen under Alt, Pause under Control) has a row for each. The decoder's own tables
/// run from codes to keys and from keys to usages, so a usage or a code changed on either side
/// fails here.
const BY_USAGE: &[(u16, &[u8])] = &[
    (0x04, &[0x1E]),
    (0x05, &[0x30]),
    (0x06, &[0x2E]),
    (0x07, &[0x20]),
    (0x08, &[0x12]),
    (0x09, &[0x21]),
    (0x0A, &[0x22]),
    (0x0B, &[0x23]),
    (0x0C, &[0x17]),
    (0x0D, &[0x24]),
    (0x0E, &[0x25]),
    (0x0F, &[0x26]),
    (0x10, &[0x32]),
    (0x11, &[0x31]),
    (0x12, &[0x18]),
    (0x13, &[0x19]),
    (0x14, &[0x10]),
    (0x15, &[0x13]),
    (0x16, &[0x1F]),
    (0x17, &[0x14]),
    (0x18, &[0x16]),
    (0x19, &[0x2F]),
    (0x1A, &[0x11]),
    (0x1B, &[0x2D]),
    (0x1C, &[0x15]),
    (0x1D, &[0x2C]),
    (0x1E, &[0x02]),
    (0x1F, &[0x03]),
    (0x20, &[0x04]),
    (0x21, &[0x05]),
    (0x22, &[0x06]),
    (0x23, &[0x07]),
    (0x24, &[0x08]),
    (0x25, &[0x09]),
    (0x26, &[0x0A]),
    (0x27, &[0x0B]),
    (0x28, &[0x1C]),
    (0x29, &[0x01]),
    (0x2A, &[0x0E]),
    (0x2B, &[0x0F]),
    (0x2C, &[0x39]),
    (0x2D, &[0x0C]),
    (0x2E, &[0x0D]),
    (0x2F, &[0x1A]),
    (0x30, &[0x1B]),
    (0x31, &[0x2B]),
    (0x33, &[0x27]),
    (0x34, &[0x28]),
    (0x35, &[0x29]),
    (0x36, &[0x33]),
    (0x37, &[0x34]),
    (0x38, &[0x35]),
    (0x39, &[0x3A]),
    (0x3A, &[0x3B]),
    (0x3B, &[0x3C]),
    (0x3C, &[0x3D]),
    (0x3D, &[0x3E]),
    (0x3E, &[0x3F]),
    (0x3F, &[0x40]),
    (0x40, &[0x41]),
    (0x41, &[0x42]),
    (0x42, &[0x43]),
    (0x43, &[0x44]),
    (0x44, &[0x57]),
    (0x45, &[0x58]),
    (0x46, &[0xE0, 0x37]),
    (0x46, &[0x54]),
    (0x47, &[0x46]),
    (0x48, &[0xE1, 0x1D, 0x45]),
    (0x48, &[0xE0, 0x46]),
    (0x49, &[0xE0, 0x52]),
    (0x4A, &[0xE0, 0x47]),
    (0x4B, &[0xE0, 0x49]),
    (0x4C, &[0xE0, 0x53]),
    (0x4D, &[0xE0, 0x4F]),
    (0x4E, &[0xE0, 0x51]),
    (0x4F, &[0xE0, 0x4D]),
    (0x50, &[0xE0, 0x4B]),
    (0x51, &[0xE0, 0x50]),
    (0x52, &[0xE0, 0x48]),
    (0x53, &[0x45]),
    (0x54, &[0xE0, 0x35]),
    (0x55, &[0x37]),
    (0x56, &[0x4A]),
    (0x57, &[0x4E]),
    (0x58, &[0xE0, 0x1C]),
    (0x59, &[0x4F]),
    (0x5A, &[0x50]),
    (0x5B, &[0x51]),
    (0x5C, &[0x4B]),
    (0x5D, &[0x4C]),
    (0x5E, &[0x4D]),
    (0x5F, &[0x47]),
    (0x60, &[0x48]),
    (0x61, &[0x49]),
    (0x62, &[0x52]),
    (0x63, &[0x53]),
    (0x64, &[0x56]),
    (0x65, &[0xE0, 0x5D]),
    (0xE0, &[0x1D]),
    (0xE1, &[0x2A]),
    (0xE2, &[0x38]),
    (0xE3, &[0xE0, 0x5B]),
    (0xE4, &[0xE0, 0x1D]),
    (0xE5, &[0x36]),
    (0xE6, &[0xE0, 0x38]),
    (0xE7, &[0xE0, 0x5C]),
];

/// The break code of a make code: every byte but a prefix with bit 7 set.
fn break_of(make: &[u8]) -> Vec<u8> {
    make.iter()
        .map(|&b| if b == 0xE0 || b == 0xE1 { b } else { b | 0x80 })
        .collect()
}

/// Feeds `bytes` to `d` and returns the events.
fn events(d: &mut Decoder, bytes: &[u8]) -> Vec<Event> {
    bytes.iter().filter_map(|&b| d.feed(b)).collect()
}

fn usages(found: &[Event]) -> Vec<(u16, bool)> {
    found.iter().map(|e| (e.key.usage(), e.pressed)).collect()
}

#[test]
fn every_key_and_no_other_gives_its_usage() {
    for &(usage, make) in BY_USAGE {
        let mut d = Decoder::new();
        for (bytes, pressed) in [(make.to_vec(), true), (break_of(make), false)] {
            for (i, &b) in bytes.iter().enumerate() {
                let event = d.feed(b);
                if i + 1 < bytes.len() {
                    assert_eq!(
                        event, None,
                        "{bytes:02x?}: only the last byte gives the event"
                    );
                } else {
                    let e = event.unwrap_or_else(|| panic!("{bytes:02x?} gives no event"));
                    assert_eq!((e.key.usage(), e.pressed), (usage, pressed), "{bytes:02x?}");
                }
            }
            assert!(d.at_rest() && d.unknown() == 0, "{bytes:02x?}");
        }
        assert!(
            (0x04..=0x65).contains(&usage) || (0xE0..=0xE7).contains(&usage),
            "{usage:#x}"
        );
    }
    // Every other one-byte code and `E0` form, make and break, names no key, and is counted.
    for code in 0u8..0x80 {
        for prefix in [None, Some(0xE0)] {
            let make: Vec<u8> = prefix.into_iter().chain([code]).collect();
            if BY_USAGE.iter().any(|&(_, m)| m == make.as_slice()) {
                continue;
            }
            // 0x60 and 0x61 have no break code: bit 7 set makes them the prefixes `E0` and `E1`,
            // which the tests below cover.
            let breaks = (code != 0x60 && code != 0x61).then(|| break_of(&make));
            for bytes in core::iter::once(make).chain(breaks) {
                let mut d = Decoder::new();
                assert_eq!(events(&mut d, &bytes), [], "{bytes:02x?} is no key");
                assert_eq!(d.unknown(), 1, "{bytes:02x?} is counted once");
                assert!(d.at_rest(), "{bytes:02x?}");
            }
        }
    }
}

#[test]
fn pause_is_one_key_and_none_of_its_bytes_is_another() {
    let a = (Key::A.usage(), true);
    let a_up = (Key::A.usage(), false);
    let pause = Key::Pause.usage();
    let mut d = Decoder::new();
    let found = events(
        &mut d,
        &[
            0x1E, 0xE1, 0x1D, 0x45, 0xE1, 0x9D, 0xC5, 0x9E, 0xE0, 0x46, 0xE0, 0xC6,
        ],
    );
    assert_eq!(
        usages(&found),
        [
            a,
            (pause, true),
            (pause, false),
            a_up,
            (pause, true),
            (pause, false)
        ]
    );
    assert_eq!(d.unknown(), 0);
    // A make and a break mixed, or another key's bytes, after `E1` are not Pause, and nothing else.
    for broken in [
        [0xE1, 0x1D, 0xC5],
        [0xE1, 0x9D, 0x45],
        [0xE1, 0x1D, 0x46],
        [0xE1, 0x1E, 0x45],
    ] {
        let mut d = Decoder::new();
        assert_eq!(events(&mut d, &broken), [], "{broken:02x?}");
        assert_eq!(d.unknown(), 1, "{broken:02x?}");
        assert_eq!(
            usages(&events(&mut d, &[0x1E])),
            [a],
            "{broken:02x?}: ready again"
        );
    }
}

#[test]
fn a_broken_sequence_is_counted_and_the_next_prefix_starts_afresh() {
    let up = (Key::Up.usage(), true);
    let pause = (Key::Pause.usage(), true);
    for (bytes, want, counted) in [
        (&[0xE0, 0xE0, 0x48][..], up, 1),
        (&[0xE1, 0xE0, 0x48][..], up, 1),
        (&[0xE1, 0x1D, 0xE0, 0x48][..], up, 1),
        (&[0xE0, 0xE1, 0x1D, 0x45][..], pause, 1),
        // The "fake shift" some keyboards send around a grey key: no document read names it.
        (&[0xE0, 0x2A, 0xE0, 0x48][..], up, 1),
        (&[0x00, 0x7F, 0x55, 0xE0, 0x48][..], up, 3),
    ] {
        let mut d = Decoder::new();
        assert_eq!(usages(&events(&mut d, bytes)), [want], "{bytes:02x?}");
        assert_eq!(d.unknown(), counted, "{bytes:02x?}");
        assert!(d.at_rest());
    }
}

#[test]
fn keypad_enter_and_slash_are_keys_of_their_own() {
    let mut d = Decoder::new();
    let found = events(&mut d, &[0x1C, 0xE0, 0x1C, 0x35, 0xE0, 0x35]);
    assert_eq!(
        found.iter().map(|e| e.key).collect::<Vec<_>>(),
        [Key::Enter, Key::KeypadEnter, Key::Slash, Key::KeypadSlash]
    );
}

/// From any state, two more bytes that are not prefixes bring the decoder to rest, and it gives an
/// event only at rest (KB11: the state is bounded, and no input keeps it busy).
#[test]
fn every_state_comes_to_rest_within_two_bytes() {
    for a in 0..=0xFFu8 {
        for b in 0..=0xFFu8 {
            let mut d = Decoder::new();
            for byte in [a, b, 0x00, 0x00] {
                if d.feed(byte).is_some() {
                    assert!(d.at_rest(), "{a:#04x} {b:#04x}");
                }
            }
            assert!(d.at_rest(), "{a:#04x} {b:#04x}");
        }
    }
}

/// Any byte stream from the controller decodes consistently: a byte that gives a key event is
/// never counted and leaves the decoder at rest, any other byte is counted at most once, an event's
/// usage is one the page names for a key here, and its direction is its last byte's bit 7 (§72).
#[test]
fn any_scancode_stream_decodes_consistently() {
    use crate::testing::{Rng, mutate};
    let seed: Vec<u8> = [
        0x2A, 0x18, 0x98, 0xAA, 0x13, 0x93, 0xE0, 0x48, 0xE0, 0xC8, 0x1D, 0x9D, 0x1C, 0xE1, 0x1D,
        0x45, 0xE1, 0x9D, 0xC5,
    ]
    .to_vec();
    let mut rng = Rng::new(0x5053_325F);
    let mut found = 0usize;
    let cases = crate::testing::cases(4000);
    for case in 0..cases {
        let mut bytes = seed.clone();
        mutate(&mut bytes, &mut rng);
        for _ in 0..rng.below(16) {
            bytes.push(rng.byte());
        }
        let mut d = Decoder::new();
        for &b in &bytes {
            let before = d.unknown();
            let event = d.feed(b);
            let counted = d.unknown() - before;
            match event {
                Some(e) => {
                    found += 1;
                    assert_eq!(counted, 0, "case {case}");
                    assert!(d.at_rest(), "case {case}");
                    assert_eq!(e.pressed, b & 0x80 == 0, "case {case}");
                    let u = e.key.usage();
                    assert!(
                        (0x04..=0x65).contains(&u) || (0xE0..=0xE7).contains(&u),
                        "{u:#x}"
                    );
                }
                None => assert!(counted <= 1, "case {case}"),
            }
        }
    }
    // The seed alone gives thirteen events; most mutated streams keep several of them.
    assert!(
        found > cases.saturating_mul(4),
        "{found} events from {cases} streams"
    );
}

#[test]
fn the_count_saturates() {
    let mut d = Decoder {
        state: State::Idle,
        unknown: u32::MAX - 1,
    };
    for _ in 0..3 {
        assert_eq!(d.feed(0x00), None);
    }
    assert_eq!(d.unknown(), u32::MAX);
}

/// Bytes through the decoder and the US layout above the kernel (`intuence-keys`), as a program would
/// type them: the layout's own tests are in its crate, and these are its tests from before it
/// moved, kept from end to end.
fn typed(bytes: &[u8]) -> String {
    let mut d = Decoder::new();
    let mut modifiers = 0u8;
    let mut caps_lock = false;
    let mut out = String::new();
    for e in events(&mut d, bytes) {
        let u = e.key.usage();
        if let Some(bit) = u.checked_sub(0xE0).filter(|n| *n < 8) {
            if e.pressed {
                modifiers |= 1 << bit;
            } else {
                modifiers &= !(1 << bit);
            }
        } else if e.pressed {
            if e.key == Key::CapsLock {
                caps_lock = !caps_lock;
            } else if let Some(c) = intuence_keys::to_char(u, modifiers, caps_lock) {
                out.push(c);
            }
        }
    }
    out
}

#[test]
fn plain_lowercase_and_a_release() {
    // h e l l o (make codes), each followed by its break code.
    let bytes = [0x23, 0xA3, 0x12, 0x92, 0x26, 0xA6, 0x26, 0xA6, 0x18, 0x98];
    assert_eq!(typed(&bytes), "hello");
}

#[test]
fn shift_makes_capitals_and_symbols() {
    // LeftShift down, h, i, LeftShift up -> "HI"; then "1" and shifted "1" -> "1!".
    let bytes = [0x2A, 0x23, 0x17, 0xAA, 0x02, 0x2A, 0x02, 0xAA];
    assert_eq!(typed(&bytes), "HI1!");
}

#[test]
fn caps_lock_affects_letters_not_digits() {
    // CapsLock, a, 1, (shift)a -> "A1a".
    let bytes = [0x3A, 0x1E, 0x02, 0x2A, 0x1E, 0xAA];
    assert_eq!(typed(&bytes), "A1a");
}

#[test]
fn ctrl_types_nothing() {
    // Right Ctrl down (E0 1D), c, c up, Ctrl up, c.
    let bytes = [0xE0, 0x1D, 0x2E, 0xAE, 0xE0, 0x9D, 0x2E];
    assert_eq!(typed(&bytes), "c");
}

#[test]
fn a_full_sentence_round_trips() {
    // Each key: the character it types, its set-1 scan code, and whether Shift is held. The
    // expected text is these characters, so the test holds whatever they spell (TASKS item
    // 215): Shift+letters, plain letters, a space and Shift+1.
    const KEYS: [(char, u8, bool); 10] = [
        ('O', 0x18, true),
        ('r', 0x13, false),
        ('i', 0x17, false),
        ('g', 0x22, false),
        ('i', 0x17, false),
        ('n', 0x31, false),
        (' ', 0x39, false),
        ('O', 0x18, true),
        ('S', 0x1F, true),
        ('!', 0x02, true),
    ];
    let mut bytes = Vec::new();
    let press = |b: &mut Vec<u8>, code: u8| b.extend([code, code | 0x80]);
    let shifted = |b: &mut Vec<u8>, code: u8| b.extend([0x2A, code, code | 0x80, 0xAA]);
    for (_, code, shift) in KEYS {
        if shift {
            shifted(&mut bytes, code);
        } else {
            press(&mut bytes, code);
        }
    }
    let expected: String = KEYS.iter().map(|&(ch, _, _)| ch).collect();
    assert_eq!(typed(&bytes), expected);
}
