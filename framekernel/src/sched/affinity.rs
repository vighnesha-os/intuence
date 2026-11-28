//! Hard affinity in the scheduler (ADR-0020 S11; TASKS item 100): what the movers ask of a thread's
//! record, and the machine's one table of interned sets. The value and the table's logic are
//! `crate::affinity`'s, pure and host-tested.
//!
//! # Who reads and writes it
//!
//! A thread's hard affinity is written by its spawner before its push, and afterwards only under
//! the lock of the run queue that holds the thread, by an affinity change. The movers, [`super::migrate`]
//! and the idle pull, read it under the source's lock ([`allows`]). Nothing reads it at a switch or
//! a wake-up (S11's cost: none on a switch).
//!
//! # The table's lock
//!
//! [`SETS`]' counts are behind a lock taken with interrupts off, under which no other lock is
//! taken: an affinity change takes it before its queue section and after it, and a reap takes it
//! under the thread table's lock or a queue's, to give back what the thread held. The bitmaps are
//! read without it (`crate::affinity`, "The interned sets").
#![forbid(unsafe_code)]

use origin_frame::once::SetOnce;
use origin_frame::sync::SpinLock;
use origin_frame::sync::threads::{HARD_UNSET, Record};

use crate::affinity::{Bits, Counts, Hard};
use crate::cpu::{CpuIndex, without_interrupts};
use crate::threads;

/// The interned sets: their bitmaps, and their counts behind the table's lock.
struct Sets {
    bits: Bits,
    counts: SpinLock<Counts>,
}

/// The machine's one table, made by [`set_up`].
static SETS: SetOnce<Sets> = SetOnce::new();

/// Makes the table for CPU indexes `0..processors`. The boot flow, once, with balancing's set-up,
/// before any count of the heap is taken: what it allocates is kept for good. Without the memory
/// there is no table, and a change to a set is refused.
pub(super) fn set_up(processors: usize) {
    let made = u32::try_from(processors)
        .ok()
        .and_then(Bits::new)
        .map(|bits| Sets {
            bits,
            counts: SpinLock::new(Counts::new()),
        });
    if let Some(sets) = made {
        let _ = SETS.set(sets);
    }
}

/// Whether `record`'s hard affinity allows processor `to`. A mover or an affinity change, under the
/// lock of the queue that holds the thread (the module documentation). A value with no meaning,
/// such as a new record's before its spawner sets one, allows nothing.
pub(super) fn allows(record: &Record<threads::State>, to: CpuIndex) -> bool {
    let Ok(to) = u32::try_from(to.get()) else {
        return false;
    };
    Hard::unpack(record.hard()).is_some_and(|hard| {
        hard.allows(to, super::pull::group_holds, |set, to| {
            SETS.get().is_some_and(|sets| sets.bits.holds(set, to))
        })
    })
}

/// Gives back what `record`'s hard affinity holds, an interned set's entry, and leaves it allowing
/// nothing. Its thread has left every queue for good (a reap, an exit with no zombie, a spawn
/// refused before its push), so no mover reads it again.
fn release(record: &Record<threads::State>) {
    let held = Hard::unpack(record.hard());
    record.set_hard(HARD_UNSET);
    if let Some(Hard::Set(set)) = held {
        give_back_set(set);
    }
}

/// One hold of entry `set` given back. A release of an entry nobody holds would be a count gone
/// wrong, which could free a set a thread still holds: the kernel stops (A5).
pub(super) fn give_back_set(set: u32) {
    let Some(sets) = SETS.get() else {
        panic!("an interned set was held with no table");
    };
    let released = without_interrupts(|| sets.counts.lock().release(set));
    assert!(
        released,
        "an interned set was given back more often than taken"
    );
}

/// Gives back record `number` ([`threads::give_back`]), first what its hard affinity holds
/// ([`release`]).
pub(super) fn give_back(number: u32) {
    if let Some(record) = threads::record(number) {
        release(record);
    }
    threads::give_back(number);
}
