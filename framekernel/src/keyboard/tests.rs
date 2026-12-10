//! The keyboard core's host tests (ADR-0022, "Tests and controls", K2; TASKS item 289).

use super::*;
extern crate std;
use std::collections::HashSet;
use std::vec::Vec;

const A: u16 = 0x04;
const B: u16 = 0x05;
const LEFT_CTRL: u16 = 0xE0;
const LEFT_SHIFT: u16 = 0xE1;
const LEFT_ALT: u16 = 0xE2;
const RIGHT_CTRL: u16 = 0xE4;
const RIGHT_ALT: u16 = 0xE6;
const P1: u64 = 101;
const P2: u64 = 102;
const P3: u64 = 103;

type Kernel = Keyboard<CAPACITY>;

fn lent(k: &mut Kernel, holder: u64) -> Loan {
    k.begin_loan(holder, false).expect("the lend")
}

fn read_all<const CAP: usize>(k: &mut Keyboard<CAP>, loan: u64) -> Vec<Event> {
    let mut out = [Event {
        time: 0,
        usage: 0,
        kind: Kind::Released,
        modifiers: 0,
        dropped_before: false,
    }; CAPACITY];
    match k.read(loan, &mut out) {
        Read::Events(n) => out.get(..n).expect("n fits").to_vec(),
        Read::ShouldWait => Vec::new(),
        Read::LoanEnded => panic!("loan {loan} has ended"),
    }
}

fn press(k: &mut Kernel, usage: u16) -> Write {
    k.write_key(usage, true, 0)
}

fn release(k: &mut Kernel, usage: u16) -> Write {
    k.write_key(usage, false, 0)
}

/// Presses and releases one key until the queue is full: every press and release is queued.
fn fill(k: &mut Kernel) {
    while k.queued() < CAPACITY {
        assert_eq!(press(k, B), Write::Queued);
        assert_eq!(release(k, B), Write::Queued);
    }
}

/// The keyboard's thread, as far as the core goes: it learns of the chords, and moves a mark
/// onto its process, setting the process's flag first (I4).
fn thread(k: &mut Kernel, flagged: &mut HashSet<u64>) {
    let _ = k.take_notice();
    if let Some(holder) = k.mark() {
        assert!(k.move_mark(holder, || {
            flagged.insert(holder);
        }));
    }
}

/// Control, Alt and Delete, pressed, then all three released.
fn chord(k: &mut Kernel) -> Write {
    press(k, LEFT_CTRL);
    press(k, LEFT_ALT);
    let write = press(k, DELETE);
    release(k, DELETE);
    release(k, LEFT_ALT);
    release(k, LEFT_CTRL);
    write
}

#[test]
fn the_queue_holds_64_events_and_no_more() {
    let mut k = Kernel::new();
    let loan = lent(&mut k, P1);
    fill(&mut k);
    assert_eq!(k.queued(), 64);
    assert_eq!(press(&mut k, A), Write::Dropped);
    assert_eq!(k.queued(), 64);
    assert_eq!(read_all(&mut k, loan.number).len(), 64);
    assert_eq!(CAPACITY * EVENT_BYTES, 1024);
}

/// From every *D* from 0 to 63, filled with every other event the rule lets in: *D* never passes
/// 63, the queue never holds more than its free places allow, and every counted key's release is
/// queued (KB8).
#[test]
fn d_stops_at_63_and_every_counted_release_fits() {
    for d0 in 0..=63u16 {
        let mut k = Kernel::new();
        let loan = lent(&mut k, P1);
        let held: Vec<u16> = (0x10..0x10 + d0).collect();
        for &usage in &held {
            assert_eq!(press(&mut k, usage), Write::Queued, "D = {d0}");
            read_all(&mut k, loan.number);
        }
        assert_eq!(k.counted(), usize::from(d0));
        // One more key: let in only while D stays at 63 or under.
        let extra = press(&mut k, 0x60);
        assert_eq!(extra == Write::Queued, d0 < 63, "D = {d0}");
        if extra == Write::Queued {
            assert_eq!(release(&mut k, 0x60), Write::Queued, "D = {d0}");
        }
        // Fill with every press, release and repeat the rule lets in.
        for _ in 0..CAPACITY {
            press(&mut k, 0x61);
            release(&mut k, 0x61);
            for &usage in &held {
                press(&mut k, usage);
            }
            assert!(k.queued() + k.counted() <= CAPACITY, "D = {d0}");
        }
        for &usage in &held {
            assert_eq!(release(&mut k, usage), Write::Queued, "D = {d0}");
        }
        assert_eq!(k.counted(), 0);
        let read = read_all(&mut k, loan.number);
        for &usage in &held {
            let last = read
                .iter()
                .rev()
                .find(|e| e.usage == usage)
                .expect("its release");
            assert_eq!(last.kind, Kind::Released, "D = {d0}");
        }
    }
}

/// I7's rule as a property, over every sequence at a queue of 4 (so *D* stops at 3), with three
/// keys, one of them a modifier. A keyboard sends the same byte for a press and a repeat, and the
/// core tells them apart by its record, so the symbols are each key's make and break, "read one"
/// and "read all": 8 symbols, every sequence up to 7 long (2,396,744 sequences, every prefix
/// among them). After each step: the queue's free places are at least *D*; a key's events
/// alternate press, repeats and release; a counted key's release is queued, never dropped; the
/// event after a drop carries the flag, and no other; the modifiers byte is this loan's; and
/// `readable` is raised exactly while an event is queued.
#[test]
fn the_drop_rule_holds_for_every_sequence_at_capacity_4() {
    const TYPED: [u16; 3] = [A, B, LEFT_SHIFT];
    const LENGTH: usize = 7;

    #[derive(Clone)]
    struct Node {
        k: Keyboard<4>,
        /// Per key, whether its press is queued or read and its release not yet queued.
        open: [bool; 3],
        /// A drop since the last event queued.
        pending: bool,
    }

    fn step(node: &mut Node, symbol: usize, loan: u64) {
        let before = node.k.queued();
        match symbol {
            0..=5 => {
                let i = symbol / 2;
                let usage = *TYPED.get(i).expect("a key");
                let make = symbol.is_multiple_of(2);
                let was_open = *node.open.get(i).expect("a key");
                let write = node.k.write_key(usage, make, 0);
                if !make && was_open {
                    assert_eq!(
                        write,
                        Write::Queued,
                        "a counted key's release is never dropped"
                    );
                }
                match write {
                    Write::Queued => {
                        let e = node.k.newest().expect("an event");
                        assert_eq!(e.usage, usage);
                        let want = match (make, was_open) {
                            (true, false) => Kind::Pressed,
                            (true, true) => Kind::Repeated,
                            (false, true) => Kind::Released,
                            (false, false) => panic!("a release of a key not pressed"),
                        };
                        assert_eq!(e.kind, want);
                        assert_eq!(e.dropped_before, node.pending, "the flag");
                        node.pending = false;
                        if let Some(open) = node.open.get_mut(i) {
                            *open = make;
                        }
                        let shift = *node.open.get(2).expect("Shift");
                        assert_eq!(e.modifiers, if shift { 0b10 } else { 0 });
                    }
                    Write::Dropped => node.pending = true,
                    Write::Withheld => assert!(!make && !was_open),
                    other => panic!("{other:?}"),
                }
            }
            6 | 7 => {
                let mut out = [Event {
                    time: 0,
                    usage: 0,
                    kind: Kind::Released,
                    modifiers: 0,
                    dropped_before: false,
                }; 4];
                let want = if symbol == 6 { 1 } else { 4 };
                let read = node.k.read(loan, out.get_mut(..want).expect("fits"));
                match read {
                    Read::Events(n) => assert_eq!(n, before.min(want)),
                    Read::ShouldWait => assert_eq!(before, 0),
                    Read::LoanEnded => panic!("the loan is on"),
                }
            }
            _ => unreachable!(),
        }
        let d = node.k.counted();
        assert_eq!(d, node.open.iter().filter(|&&o| o).count(), "D");
        assert!(node.k.queued() + d <= 4, "free places at least D");
        assert!(d <= 3, "D stops at 3");
        assert_eq!(node.k.readable(loan), node.k.queued() > 0, "readable");
    }

    fn walk(node: &Node, depth: usize, loan: u64, visited: &mut usize) {
        if depth == LENGTH {
            return;
        }
        for symbol in 0..8 {
            let mut next = node.clone();
            step(&mut next, symbol, loan);
            *visited += 1;
            walk(&next, depth + 1, loan, visited);
        }
    }

    let started = std::time::Instant::now();
    let mut k = Keyboard::<4>::new();
    let loan = k.begin_loan(P1, false).expect("the lend").number;
    let root = Node {
        k,
        open: [false; 3],
        pending: false,
    };
    let mut visited = 0;
    walk(&root, 0, loan, &mut visited);
    assert_eq!(visited, 2_396_744);
    std::println!(
        "keyboard: the drop rule held over {visited} sequences of up to {LENGTH} symbols in {} ms",
        started.elapsed().as_millis()
    );
}

#[test]
fn the_event_after_a_drop_carries_the_flag_and_only_it() {
    let mut k = Kernel::new();
    let loan = lent(&mut k, P1);
    fill(&mut k);
    assert_eq!(press(&mut k, A), Write::Dropped);
    assert_eq!(
        release(&mut k, A),
        Write::Dropped,
        "a dropped press's release is dropped too"
    );
    assert_eq!(k.dropped(), 2);
    assert!(
        read_all(&mut k, loan.number)
            .iter()
            .all(|e| !e.dropped_before)
    );
    assert_eq!(press(&mut k, A), Write::Queued);
    assert_eq!(release(&mut k, A), Write::Queued);
    let read = read_all(&mut k, loan.number);
    assert_eq!(
        read.iter().map(|e| e.dropped_before).collect::<Vec<_>>(),
        [true, false]
    );
}

#[test]
fn a_loans_end_empties_the_queue_and_its_handle_reads_loan_ended() {
    let mut k = Kernel::new();
    let first = lent(&mut k, P1);
    press(&mut k, A);
    press(&mut k, B);
    assert_eq!(k.queued(), 2);
    assert!(k.end_loan(first.number));
    assert_eq!(k.queued(), 0);
    let mut out = [Event {
        time: 0,
        usage: 0,
        kind: Kind::Released,
        modifiers: 0,
        dropped_before: false,
    }; 4];
    assert_eq!(k.read(first.number, &mut out), Read::LoanEnded);
    let second = lent(&mut k, P2);
    assert_ne!(second.number, first.number);
    assert_eq!(k.read(second.number, &mut out), Read::ShouldWait);
    assert_eq!(k.read(first.number, &mut out), Read::LoanEnded);
    // Ending it again changes nothing.
    let before = k.clone();
    assert!(!k.end_loan(first.number));
    assert!(k == before);
}

#[test]
fn readable_is_raised_while_an_event_is_queued_and_after_the_end_and_not_otherwise() {
    let mut k = Kernel::new();
    assert!(!k.readable(0) && !k.readable(1), "no loan yet");
    let first = lent(&mut k, P1).number;
    assert!(!k.readable(first));
    press(&mut k, A);
    assert!(k.readable(first));
    read_all(&mut k, first);
    assert!(!k.readable(first));
    k.end_loan(first);
    assert!(k.readable(first), "raised at the end");
    assert!(!k.readable(first + 1), "a loan not yet begun");
}

/// An ended loan's signal never changes again, so its handle gets no wake and no packet for the
/// keys typed to the next holder (I1).
#[test]
fn an_ended_loans_handle_is_never_woken_by_the_next_holders_keys() {
    let mut k = Kernel::new();
    let first = lent(&mut k, P1).number;
    press(&mut k, A);
    k.end_loan(first);
    let second = lent(&mut k, P2).number;
    let mut raised_for_second = 0;
    for round in 0..10u16 {
        for usage in [B, LEFT_SHIFT, B] {
            let was = k.readable(second);
            k.write_key(usage, round.is_multiple_of(2), 0);
            assert!(
                k.readable(first),
                "the first loan's signal stays as its end left it"
            );
            if !was && k.readable(second) {
                raised_for_second += 1;
            }
        }
        read_all(&mut k, second);
        assert!(k.readable(first));
    }
    assert!(raised_for_second > 0);
}

/// I6: a release or repeat of a key down before the loan began goes to nobody, and the next press
/// starts a new pair; across a hand-over, the new holder gets no release of the old one's key.
#[test]
fn a_key_held_across_a_loans_start_goes_to_nobody() {
    let mut k = Kernel::new();
    assert_eq!(press(&mut k, A), Write::NotLent);
    let first = lent(&mut k, P1).number;
    assert_eq!(
        press(&mut k, A),
        Write::Withheld,
        "a repeat of a key down before the loan"
    );
    assert_eq!(release(&mut k, A), Write::Withheld);
    assert_eq!(press(&mut k, A), Write::Queued);
    assert_eq!(release(&mut k, A), Write::Queued);
    // B pressed under the first loan, still down at the hand-over.
    assert_eq!(press(&mut k, B), Write::Queued);
    k.end_loan(first);
    let second = lent(&mut k, P2).number;
    assert_eq!(press(&mut k, B), Write::Withheld);
    assert_eq!(release(&mut k, B), Write::Withheld);
    assert_eq!(k.queued(), 0);
    assert_eq!(press(&mut k, B), Write::Queued);
    let read = read_all(&mut k, second);
    assert_eq!(read.len(), 1);
    assert_eq!(read.first().map(|e| e.kind), Some(Kind::Pressed));
}

#[test]
fn the_modifiers_byte_counts_only_this_loans_keys() {
    let mut k = Kernel::new();
    let first = lent(&mut k, P1).number;
    press(&mut k, LEFT_SHIFT);
    k.end_loan(first);
    let second = lent(&mut k, P2).number;
    press(&mut k, A);
    press(&mut k, LEFT_CTRL);
    release(&mut k, A);
    let read = read_all(&mut k, second);
    assert_eq!(
        read.iter()
            .map(|e| (e.usage, e.modifiers))
            .collect::<Vec<_>>(),
        [(A, 0), (LEFT_CTRL, 0b1), (A, 0b1)],
        "Shift, held from the first loan, is in none of them"
    );
}

#[test]
fn the_chords_delete_never_enters_the_queue() {
    for (control, alt) in [
        (LEFT_CTRL, LEFT_ALT),
        (RIGHT_CTRL, RIGHT_ALT),
        (LEFT_CTRL, RIGHT_ALT),
    ] {
        let mut k = Kernel::new();
        let loan = lent(&mut k, P1);
        press(&mut k, control);
        press(&mut k, alt);
        assert_eq!(k.queued(), 2);
        assert_eq!(press(&mut k, DELETE), Write::Chord(Some(loan)));
        assert_eq!(k.queued(), 0, "the loan ended and its queue emptied");
        assert_eq!(k.present(), None);
        assert_eq!(k.mark(), Some(P1));
        assert_eq!(k.take_notice(), Some(Some(P1)));
        assert_eq!(press(&mut k, DELETE), Write::ChordKey, "its repeat");
        assert_eq!(release(&mut k, DELETE), Write::ChordKey, "its release");
        // With nothing lent, the chord ends nothing, and the thread is still told.
        assert_eq!(press(&mut k, DELETE), Write::Chord(None));
        assert_eq!(k.take_notice(), Some(None));
    }
    // Delete alone, or with only one of the two, is a key like any other.
    let mut k = Kernel::new();
    let loan = lent(&mut k, P1).number;
    for with in [None, Some(LEFT_CTRL), Some(LEFT_ALT)] {
        if let Some(usage) = with {
            press(&mut k, usage);
        }
        assert_eq!(press(&mut k, DELETE), Write::Queued);
        assert_eq!(release(&mut k, DELETE), Write::Queued);
        if let Some(usage) = with {
            release(&mut k, usage);
        }
    }
    assert!(read_all(&mut k, loan).iter().any(|e| e.usage == DELETE));
    assert_eq!(k.take_notice(), None);
}

/// KB5: the filter's record is every key's, so Control and Alt pressed under an earlier loan, or
/// with nothing lent, still make the chord.
#[test]
fn the_chord_is_caught_across_a_hand_over() {
    let mut k = Kernel::new();
    let first = lent(&mut k, P1).number;
    press(&mut k, RIGHT_CTRL);
    k.end_loan(first);
    press(&mut k, LEFT_ALT);
    let second = lent(&mut k, P2);
    assert_eq!(press(&mut k, DELETE), Write::Chord(Some(second)));
    assert_eq!(k.mark(), Some(P2));
}

#[test]
fn the_chord_is_caught_with_a_full_queue() {
    let mut k = Kernel::new();
    let loan = lent(&mut k, P1);
    fill(&mut k);
    assert_eq!(press(&mut k, LEFT_CTRL), Write::Dropped);
    assert_eq!(press(&mut k, RIGHT_ALT), Write::Dropped);
    assert_eq!(press(&mut k, DELETE), Write::Chord(Some(loan)));
    assert_eq!(k.queued(), 0);
}

/// P11: between the chord and the thread's move, the escaped process, and everyone else, is
/// refused; ending its loan again changes nothing; once moved, its flag refuses it.
#[test]
fn the_escaped_process_is_refused_before_the_thread_has_run() {
    let mut k = Kernel::new();
    let loan = lent(&mut k, P1);
    assert_eq!(chord(&mut k), Write::Chord(Some(loan)));
    // The window: the thread has not run.
    assert!(!k.may_lend(P1, false));
    assert_eq!(k.begin_loan(P1, false), Err(Refused::Escaped));
    assert!(
        !k.may_lend(P2, false),
        "nobody, while the mark has not moved"
    );
    // KB1's way ends the same loan again, and changes nothing.
    let before = k.clone();
    assert!(!k.end_loan(loan.number));
    assert!(k == before);
    // The thread runs.
    let mut flagged = HashSet::new();
    assert_eq!(k.take_notice(), Some(Some(P1)));
    thread(&mut k, &mut flagged);
    assert_eq!(k.mark(), None);
    assert!(!k.may_lend(P1, flagged.contains(&P1)));
    assert!(k.may_lend(P2, flagged.contains(&P2)));
}

/// Two escapes in a row: both processes stay refused for the rest of the boot.
#[test]
fn after_two_escapes_both_processes_are_refused() {
    let mut k = Kernel::new();
    let mut flagged = HashSet::new();
    let first = lent(&mut k, P1);
    assert_eq!(chord(&mut k), Write::Chord(Some(first)));
    thread(&mut k, &mut flagged);
    let second = k
        .begin_loan(P2, flagged.contains(&P2))
        .expect("another process");
    assert_eq!(chord(&mut k), Write::Chord(Some(second)));
    thread(&mut k, &mut flagged);
    for holder in [P1, P2] {
        assert!(!k.may_lend(holder, flagged.contains(&holder)), "{holder}");
        assert_eq!(
            k.begin_loan(holder, flagged.contains(&holder)),
            Err(Refused::Escaped)
        );
    }
    assert!(k.may_lend(P3, flagged.contains(&P3)));
}

/// The chord, then the escaped process closes its display before the thread runs: every lend is
/// refused until the mark has moved, and the escaped process for the rest of the boot.
#[test]
fn a_mark_not_yet_moved_refuses_every_lend() {
    let mut k = Kernel::new();
    let mut flagged = HashSet::new();
    let first = lent(&mut k, P1);
    assert_eq!(chord(&mut k), Write::Chord(Some(first)));
    // P1 closes its display handle: its display loan is over, so KB2's check alone would let
    // another process have the display and the keyboard.
    assert_eq!(k.begin_loan(P2, false), Err(Refused::Escaped));
    assert!(!k.may_lend(P3, false));
    thread(&mut k, &mut flagged);
    let second = lent(&mut k, P2);
    k.end_loan(second.number);
    let third = lent(&mut k, P3);
    k.end_loan(third.number);
    assert!(!k.may_lend(P1, flagged.contains(&P1)));
    assert_eq!(
        k.begin_loan(P1, flagged.contains(&P1)),
        Err(Refused::Escaped)
    );
}

#[test]
fn a_lend_while_lent_is_refused() {
    let mut k = Kernel::new();
    lent(&mut k, P1);
    assert_eq!(k.begin_loan(P2, false), Err(Refused::Lent));
}

#[test]
fn a_usage_that_is_no_key_goes_to_nobody() {
    let mut k = Kernel::new();
    lent(&mut k, P1);
    for usage in [0x00, 0x01, 0x02, 0x03, 0xE8, 0xFF, 0x100, 0xFFFF] {
        assert_eq!(press(&mut k, usage), Write::Withheld, "{usage:#x}");
        assert_eq!(release(&mut k, usage), Write::Withheld, "{usage:#x}");
    }
    assert_eq!(k.queued(), 0);
}

/// I3's layout: 16 bytes, little-endian, every one written.
#[test]
fn an_event_is_16_bytes_and_every_one_is_written() {
    let event = Event {
        time: 0x0102_0304_0506_0708,
        usage: 0x00E1,
        kind: Kind::Repeated,
        modifiers: 0b1000_0010,
        dropped_before: true,
    };
    assert_eq!(
        event.to_bytes(),
        [
            0x08, 0x07, 0x06, 0x05, 0x04, 0x03, 0x02, 0x01, 0x07, 0x00, 0xE1, 0x00, 3, 0x82, 1, 0
        ]
    );
    let quiet = Event {
        dropped_before: false,
        kind: Kind::Released,
        ..event
    };
    assert_eq!(quiet.to_bytes().get(12..), Some(&[2, 0x82, 0, 0][..]));
}

/// KB9: the core's `Debug` gives counts and the loan, never a key.
#[test]
fn the_debug_output_names_no_key() {
    let mut k = Kernel::new();
    lent(&mut k, P1);
    press(&mut k, A);
    let text = std::format!("{k:?}");
    assert!(text.contains("queued: 1"), "{text}");
    assert!(!text.contains("usage") && !text.contains("time"), "{text}");
}

/// T1 (K3): after the handler forgets the keys down, a chord needs Control and Alt pressed again,
/// whether or not anything is lent.
#[test]
fn a_chord_after_a_resync_needs_control_and_alt_again() {
    let mut k = Kernel::new();
    let loan = lent(&mut k, P1);
    press(&mut k, LEFT_CTRL);
    press(&mut k, LEFT_ALT);
    k.forget_down();
    assert_eq!(
        press(&mut k, DELETE),
        Write::Queued,
        "no chord: Control and Alt are forgotten"
    );
    assert_eq!(release(&mut k, DELETE), Write::Queued);
    // Pressed again: each is a press to its holder, and the chord is made.
    assert_eq!(press(&mut k, LEFT_CTRL), Write::Queued);
    assert_eq!(press(&mut k, LEFT_ALT), Write::Queued);
    assert_eq!(press(&mut k, DELETE), Write::Chord(Some(loan)));

    let mut k = Kernel::new();
    press(&mut k, RIGHT_CTRL);
    press(&mut k, RIGHT_ALT);
    k.forget_down();
    assert_eq!(press(&mut k, DELETE), Write::NotLent);
    assert_eq!(k.take_notice(), None);
}

/// T1 (K3): a release the present loan is owed is still queued after the clear, a dropped press's
/// release is still a drop, and the chord's Delete still goes to nobody.
#[test]
fn what_the_loan_is_owed_survives_a_resync() {
    let mut k = Kernel::new();
    let loan = lent(&mut k, P1).number;
    assert_eq!(press(&mut k, A), Write::Queued);
    k.forget_down();
    assert_eq!(k.counted(), 1, "the press is still counted in D");
    assert_eq!(release(&mut k, A), Write::Queued);
    assert_eq!(k.counted(), 0);
    let events = read_all(&mut k, loan);
    assert_eq!(events.len(), 2);
    assert!(matches!(events.get(1), Some(e) if e.usage == A && e.kind == Kind::Released));

    // A press dropped by the rule, then the clear: its release is a drop too.
    let mut k = Kernel::new();
    let _ = lent(&mut k, P1);
    fill(&mut k);
    assert_eq!(press(&mut k, A), Write::Dropped);
    k.forget_down();
    assert_eq!(release(&mut k, A), Write::Dropped);

    // The chord's Delete, still down across the clear: its repeat and release go to nobody.
    let mut k = Kernel::new();
    let _ = lent(&mut k, P1);
    press(&mut k, LEFT_CTRL);
    press(&mut k, LEFT_ALT);
    assert!(matches!(press(&mut k, DELETE), Write::Chord(Some(_))));
    k.forget_down();
    assert_eq!(press(&mut k, DELETE), Write::ChordKey);
    assert_eq!(release(&mut k, DELETE), Write::ChordKey);
}
