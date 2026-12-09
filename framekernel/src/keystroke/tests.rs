//! The keyboard interrupt step's host tests (ADR-0022; TASKS item 289, K3): T1, from the bytes a
//! keyboard sends in set 1.

use super::*;
use crate::keyboard::CAPACITY;

type Kernel = Keyboard<CAPACITY>;

const LEFT_CTRL: [u8; 1] = [0x1D];
const LEFT_ALT: [u8; 1] = [0x38];
const RIGHT_CTRL: [u8; 2] = [0xE0, 0x1D];
const RIGHT_CTRL_UP: [u8; 2] = [0xE0, 0x9D];
const GREY_DELETE: [u8; 2] = [0xE0, 0x53];
const GREY_DELETE_UP: [u8; 2] = [0xE0, 0xD3];
const A: [u8; 1] = [0x1E];
const A_UP: [u8; 1] = [0x9E];

/// Feeds every byte; what the core did with the last key completed.
fn bytes(d: &mut Decoder, k: &mut Kernel, all: &[&[u8]]) -> Option<Write> {
    let mut last = None;
    for byte in all.iter().flat_map(|b| b.iter()) {
        if let Some(write) = write_byte(d, k, *byte, 0) {
            last = Some(write);
        }
    }
    last
}

/// Right Control's break loses its last byte, and the next key's prefix arrives inside it: the keys
/// down are forgotten, so the Delete is a key for the holder, not the chord.
#[test]
fn a_break_lost_inside_a_sequence_leaves_no_control_down() {
    let (mut d, mut k) = (Decoder::new(), Kernel::new());
    let loan = k.begin_loan(7, false).expect("the lend");
    bytes(&mut d, &mut k, &[&LEFT_ALT, &RIGHT_CTRL, &[0xE0]]);
    assert_eq!(bytes(&mut d, &mut k, &[&GREY_DELETE]), Some(Write::Queued));
    assert_eq!(
        bytes(&mut d, &mut k, &[&GREY_DELETE_UP]),
        Some(Write::Queued)
    );
    assert_eq!(k.present(), Some(loan));
    // Alt and Control pressed again make the chord.
    assert_eq!(
        bytes(&mut d, &mut k, &[&LEFT_ALT, &RIGHT_CTRL, &GREY_DELETE]),
        Some(Write::Chord(Some(loan)))
    );
}

/// The bytes some keyboards send around the grey keys under Num Lock name no key and are not a
/// loss: Control, Alt and the grey Delete still make the chord.
#[test]
fn the_grey_keys_extra_bytes_do_not_clear() {
    let (mut d, mut k) = (Decoder::new(), Kernel::new());
    let loan = k.begin_loan(7, false).expect("the lend");
    bytes(&mut d, &mut k, &[&LEFT_CTRL, &LEFT_ALT]);
    assert_eq!(
        bytes(&mut d, &mut k, &[&[0xE0, 0x2A], &GREY_DELETE]),
        Some(Write::Chord(Some(loan)))
    );
}

/// A prefix inside Pause's sequence is a loss too; a key between whole sequences is not.
#[test]
fn only_a_prefix_inside_a_key_clears() {
    let (mut d, mut k) = (Decoder::new(), Kernel::new());
    let loan = k.begin_loan(7, false).expect("the lend");
    bytes(
        &mut d,
        &mut k,
        &[
            &LEFT_CTRL,
            &LEFT_ALT,
            &A,
            &A_UP,
            &RIGHT_CTRL,
            &RIGHT_CTRL_UP,
        ],
    );
    assert_eq!(
        bytes(&mut d, &mut k, &[&GREY_DELETE]),
        Some(Write::Chord(Some(loan))),
        "whole sequences clear nothing"
    );

    let (mut d, mut k) = (Decoder::new(), Kernel::new());
    let _ = k.begin_loan(7, false).expect("the lend");
    bytes(&mut d, &mut k, &[&LEFT_CTRL, &LEFT_ALT, &[0xE1, 0x1D]]);
    assert_eq!(bytes(&mut d, &mut k, &[&GREY_DELETE]), Some(Write::Queued));
}

/// A prefix completes nothing; a byte that names no key reaches the core not at all.
#[test]
fn a_prefix_and_an_unknown_byte_give_nothing() {
    let (mut d, mut k) = (Decoder::new(), Kernel::new());
    let _ = k.begin_loan(7, false).expect("the lend");
    assert_eq!(write_byte(&mut d, &mut k, 0xE0, 0), None);
    assert_eq!(write_byte(&mut d, &mut k, 0x2A, 0), None);
    assert_eq!(k.queued(), 0);
    assert_eq!(d.unknown(), 1);
}
