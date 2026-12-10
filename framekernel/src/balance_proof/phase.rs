//! Where "load balancing"'s kick case places each wake-up against its waker's processor's tick, and
//! whether the verdict finds that placement inside its window (TASKS item 213; ADR-0013 R1 (b)).
//!
//! The waker wakes each wakee once its last reading of that processor's tick mark and counter lies
//! at least a period divided by [`AFTER_TICK`] and at most a period divided by [`AT_MOST`] after
//! the latest tick ([`waker_window`]; TASKS item 207). The verdict checks the recorded reading
//! against a window of its own ([`placed`], [`verdict_window`]), with constants of its own, so
//! that a fault moving the waker's window does not move the verdict's: a waker that wakes at the
//! wrong phase, as before item 207, is refused at every boot (item 207's controls C207-1 and
//! C207-2 were not). That is a check of the case's own precondition, a decision the proof's code
//! makes, so a correct waker cannot fail it, whatever the machine's timing (the coordinating
//! session's ruling Q1 on TASKS item 213's contract).
//!
//! Both windows are in TSC ticks of the waker's processor, compared as the waker's own
//! `since >= after` compares: a bound converted to microseconds and rounded could refuse a correct
//! wake-up at exactly a tenth of a period, and CI's smallest offsets sit on that edge (the same
//! ruling). What the reading does not cover, the moment from it to the wake-up, nothing here
//! bounds: the kick line reports it, judged by nothing.
//!
//! It imports nothing, so the library's host tests compile it as the kernel does (the ruling Q4).

/// The waker wakes each wakee at least a period divided by this after its own processor's tick,
/// δ = T/10 (TASKS item 207; the coordinating session's ruling Q3 on its contract). The kicked
/// processor then has at least half a period before the waker's processor's next tick could run
/// the woken thread there first.
pub(super) const AFTER_TICK: u64 = 10;

/// And at most a period divided by this after it (TASKS item 207's review, R207-1): a reading
/// already past it waits for the next tick.
pub(super) const AT_MOST: u64 = 2;

/// The verdict's window starts a period divided by this after the tick: its own constant, not
/// [`AFTER_TICK`].
const FROM: u64 = 10;

/// And ends a period divided by this after it: its own constant, not [`AT_MOST`].
const TO: u64 = 2;

/// The waker's window for a period of `period` TSC ticks: the least and the most it lets pass
/// between its processor's latest tick and the reading on which it wakes, both included. The least
/// is at least one tick, so that no reading of 0 is a correct waker's, whatever the period (TASKS
/// item 213's review, R213-4).
pub(super) const fn waker_window(period: u64) -> (u64, u64) {
    let least = period / AFTER_TICK;
    (if least == 0 { 1 } else { least }, period / AT_MOST)
}

/// The verdict's window for a period of `period` TSC ticks: a tenth and a half of it, both
/// included.
pub(super) const fn verdict_window(period: u64) -> (u64, u64) {
    (period / FROM, period / TO)
}

/// Where a wake-up's recorded offset lies against the verdict's window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Placed {
    /// At least a tenth and at most half of a period after the tick.
    Inside,
    /// Before a tenth of a period; or 0, no reading at all: the waker had not reached that
    /// wake-up when the verdict read it (TASKS item 213's review, R213-5).
    Early,
    /// Past half a period.
    Late,
}

/// Where a wake-up placed `offset` TSC ticks after its waker's processor's latest tick lies, for
/// a period of `period` TSC ticks: [`verdict_window`]'s bounds both included. An offset of 0 is
/// never inside, for any period.
pub(super) const fn placed(offset: u64, period: u64) -> Placed {
    let (from, to) = verdict_window(period);
    if offset == 0 || offset < from {
        Placed::Early
    } else if offset > to {
        Placed::Late
    } else {
        Placed::Inside
    }
}

#[cfg(test)]
mod tests {
    use super::{Placed, placed, verdict_window, waker_window};

    /// The timer's rate the kernel runs (`intuence_frame::timer::HZ`), as a number here: this file
    /// imports nothing.
    const HZ: u64 = 100;

    /// TSC frequencies, in Hz, as the kernel's calibration may give them: from 100 MHz to 10 GHz
    /// in steps of 999,983 Hz, a prime, so that most periods do not divide by ten, and some that
    /// calibrations give exactly.
    fn frequencies() -> impl Iterator<Item = u64> {
        let stepped = (100_000_000u64..=10_000_000_000).step_by(999_983);
        let named = [
            1_000_000_000,
            2_100_000_003,
            2_400_000_000,
            2_995_200_000,
            3_000_000_001,
            3_700_000_007,
        ];
        stepped.chain(named)
    }

    /// Periods in TSC ticks, each computed as the kernel computes both: `tsc_hz / HZ`.
    fn periods() -> impl Iterator<Item = u64> {
        frequencies().map(|tsc_hz| tsc_hz / HZ)
    }

    /// The waker's window lies inside the verdict's, in TSC ticks, at every frequency, each window
    /// computed from its own period with the kernel's own integer expressions: the waker's from
    /// `new_shared`'s `tick: tsc_hz / crate::timer::HZ`, the verdict's from `kick`'s
    /// `period = tsc_hz / crate::timer::HZ` (the coordinating session's ruling on TASKS item 213's
    /// review, R213-9), so that rounding is tested where it happens. And at every period of two
    /// ticks or more: a correct waker's reading is never refused, and never 0 (R213-4).
    #[test]
    fn the_wakers_window_lies_inside_the_verdicts() {
        let inside = |waker_period: u64, verdict_period: u64| {
            let (least, most) = waker_window(waker_period);
            let (from, to) = verdict_window(verdict_period);
            assert!(
                1 <= least && from <= least && least <= most && most <= to,
                "periods {waker_period} and {verdict_period}: the waker's [{least}, {most}], the verdict's [{from}, {to}]"
            );
        };
        for tsc_hz in frequencies() {
            let tick = tsc_hz / HZ;
            let period = tsc_hz / HZ;
            inside(tick, period);
        }
        for period in 2..=40 {
            inside(period, period);
        }
    }

    /// A tenth of a period is inside, counted in ticks as the waker counts: one tick before it is
    /// refused as early.
    #[test]
    fn the_lower_bound_is_inclusive_and_one_tick_below_is_refused() {
        for period in periods() {
            let tenth = period / 10;
            assert_eq!(placed(tenth, period), Placed::Inside, "period {period}");
            assert_eq!(placed(tenth - 1, period), Placed::Early, "period {period}");
        }
    }

    /// Half a period is inside: one tick past it is refused as late.
    #[test]
    fn the_upper_bound_is_inclusive_and_one_tick_above_is_refused() {
        for period in periods() {
            let half = period / 2;
            assert_eq!(placed(half, period), Placed::Inside, "period {period}");
            assert_eq!(placed(half + 1, period), Placed::Late, "period {period}");
        }
    }

    /// No reading is never inside, even for a period so short that its tenth is 0.
    #[test]
    fn an_offset_of_zero_is_refused() {
        for period in (0..=40).chain(periods()) {
            assert_eq!(placed(0, period), Placed::Early, "period {period}");
        }
    }
}
