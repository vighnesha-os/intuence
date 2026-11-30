//! `AtomicU64::try_update` in one step: the stand-in for core's that `proofs`' harness of
//! `protect` runs (TASKS item 156). It loads the value, applies the closure once, and stores the
//! closure's value if it gave one: what core's `try_update` does when no other writer changes the
//! value between its load and its compare-exchange. That is so in Kani's model, where atomics are
//! sequential and the compare-exchange never fails. It is not so on hardware, where another
//! processor can, and `protect`'s retry then is not proved.
//!
//! The same file is built into `reference`'s host tests, which hold it against core's
//! `try_update` (`the_one_step_try_update_matches_cores`).
//!
//! It stands in for core's only with a `set` that `store` takes (`Relaxed`, `Release` or
//! `SeqCst`), and `protect` passes `Relaxed`: `store` panics on an `Acquire` or `AcqRel` `set`,
//! which core's compare-exchange takes. The host test holds it against core's with `Relaxed` for
//! both orderings.

use core::sync::atomic::{AtomicU64, Ordering};

/// Core's `try_update` contract in one step: with `Some(new)`, stores `new` and returns
/// `Ok(previous)`; with `None`, stores nothing and returns `Err(previous)`.
#[allow(dead_code)]
pub(super) fn try_update_once<F: FnMut(u64) -> Option<u64>>(
    atomic: &AtomicU64,
    set: Ordering,
    fetch: Ordering,
    mut f: F,
) -> Result<u64, u64> {
    let previous = atomic.load(fetch);
    match f(previous) {
        Some(new) => {
            atomic.store(new, set);
            Ok(previous)
        }
        None => Err(previous),
    }
}
