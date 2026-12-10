//! The arithmetic of the CPU accounting proof's windows (ADR-0020 S14; TASKS items 103 and 295),
//! apart from the proof, which runs in the kernel alone, so that the host tests it.
//!
//! Each of the proof's two spinners sums the steps between its successive TSC readings, all on
//! its own processor. A step shorter than the bound is its own measure of its run; a longer one
//! is left out ("dropped"), and "switched" where it was switched away during it: where its own
//! account's count of switches away, read at each step it leaves out, moved since the last.
//! The spinner publishes its latest reading at every step, and a [`Checkpoint`] at each step it
//! leaves out. The proof reads the threads' accounts at their processor's clock, its TSC at its
//! last scheduling event, and cuts each spinner's sums at that same clock ([`Checkpoint::at`]), so
//! that both sides of a window are of one moment (TASKS item 295's one cut point). Before it, the
//! sums were read at the reader's moment, up to a tick after the clock, and a step not over at
//! the reading was in neither side.
#![forbid(unsafe_code)]

use alloc::string::String;
use core::fmt::Write;

/// A spinner's sums, in its processor's TSC ticks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Sums {
    /// Its own measure: the steps shorter than the bound.
    pub own: u64,
    /// The steps it left out.
    pub dropped: u64,
    /// Of those, the steps in which it was switched away.
    pub switched: u64,
    /// How many steps it left out.
    pub long: u64,
    /// Of those, how many were switched.
    pub long_switched: u64,
}

impl Sums {
    /// Nothing measured.
    pub const ZERO: Self = Self {
        own: 0,
        dropped: 0,
        switched: 0,
        long: 0,
        long_switched: 0,
    };
}

/// What a spinner publishes at each step it leaves out.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Checkpoint {
    /// Its sums just after that step.
    pub sums: Sums,
    /// The step's first reading: equal to `to`, with the sums zero, before it has left any out.
    pub from: u64,
    /// The step's last reading.
    pub to: u64,
    /// Whether it was switched away during the step.
    pub switched: bool,
}

impl Checkpoint {
    /// Nothing published yet.
    pub const ZERO: Self = Self {
        sums: Sums::ZERO,
        from: 0,
        to: 0,
        switched: false,
    };

    /// A spinner's checkpoint at its first reading `first`: nothing measured, nothing left out.
    #[must_use]
    pub const fn first(first: u64) -> Self {
        Self {
            from: first,
            to: first,
            ..Self::ZERO
        }
    }

    /// The spinner's checkpoint after a step from `from` to `to` that it left out.
    #[must_use]
    pub fn after(self, last: u64, from: u64, to: u64, switched: bool) -> Self {
        let step = to.saturating_sub(from);
        let mut sums = self.at_last(last);
        sums.dropped = sums.dropped.saturating_add(step);
        sums.long = sums.long.saturating_add(1);
        if switched {
            sums.switched = sums.switched.saturating_add(step);
            sums.long_switched = sums.long_switched.saturating_add(1);
        }
        Self {
            sums,
            from,
            to,
            switched,
        }
    }

    /// Its sums at `last`, its latest reading: every step since `to` was short, so its own
    /// measure grew by exactly their span.
    #[must_use]
    pub fn at_last(&self, last: u64) -> Sums {
        let mut sums = self.sums;
        sums.own = sums.own.saturating_add(last.saturating_sub(self.to));
        sums
    }

    /// Its sums at `clock`, a reading of its own processor's TSC, where `last` is its latest
    /// reading. `None` where `clock` comes before the step it left out last began: the sums at the
    /// clock are not known then, and the proof reads again.
    #[must_use]
    pub fn at(&self, last: u64, clock: u64) -> Option<Sums> {
        if last <= clock {
            // In a step not over at the clock, which began at `last`: left out so far. It is taken
            // as switched: where a spinner has not read its TSC since its processor's last
            // scheduling event, that event switched it out or has not yet resumed it.
            let open = clock - last;
            let mut sums = self.at_last(last);
            sums.dropped = sums.dropped.saturating_add(open);
            sums.switched = sums.switched.saturating_add(open);
            return Some(sums);
        }
        if clock >= self.to {
            let mut sums = self.sums;
            sums.own = sums.own.saturating_add(clock - self.to);
            return Some(sums);
        }
        if clock >= self.from {
            // Inside the step it left out last: only its part up to the clock.
            let rest = self.to - clock;
            let mut sums = self.sums;
            sums.dropped = sums.dropped.saturating_sub(rest);
            sums.long = sums.long.saturating_sub(1);
            if self.switched {
                sums.switched = sums.switched.saturating_sub(rest);
                sums.long_switched = sums.long_switched.saturating_sub(1);
            }
            return Some(sums);
        }
        None
    }
}

/// The two threads and their processor at one moment, its clock: the accounts' parts and its
/// busy time, and each spinner's sums cut at the same clock.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Reading {
    /// Each thread's run time.
    pub run: [u64; 2],
    /// Each thread's ready-wait.
    pub waited: [u64; 2],
    /// Each thread's switches away from it, of either kind.
    pub switches: [u64; 2],
    /// The processor's busy time.
    pub busy: u64,
    /// Each spinner's sums.
    pub sums: [Sums; 2],
    /// Whether both sums were cut at the clock: if not, they are as the spinners last published
    /// them, read after the clock, as before TASKS item 295.
    pub cut: bool,
    /// How many times the proof read again before this reading, for a clock its sums could be cut
    /// at.
    pub retried: u64,
}

/// One window: what each figure grew by between two [`Reading`]s.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Window {
    /// Which window it was, from 1.
    pub number: u64,
    /// Each thread's run time.
    pub run: [u64; 2],
    /// Each thread's ready-wait.
    pub waited: [u64; 2],
    /// Each thread's own measure of it.
    pub own: [u64; 2],
    /// Each thread's steps left out, less its waits: time it ran and could not see. Each wait is
    /// inside one step left out, from its last reading before the switch that ended its run to
    /// its first after the one that ended its wait. With both readings cut at their clocks, it is
    /// its run less its own measure.
    pub unseen: [u64; 2],
    /// Of `unseen`, the steps left out with a switch less the waits: the switch path's time around
    /// each wait, with anything that stalled the processor during it. Below zero where waits too
    /// short to be left out were counted in its own measure.
    pub path: [i64; 2],
    /// Of `unseen`, the steps left out with no switch: the processor stalled, or an interrupt
    /// held it, for at least the bound.
    pub stalls: [u64; 2],
    /// How many steps each left out over the window, and of those how many held a switch.
    pub long: [[u64; 2]; 2],
    /// Each thread's switches away from it over the window.
    pub switches: [u64; 2],
    /// The processor's busy time.
    pub busy: u64,
    /// How many of its two readings were cut at their clocks.
    pub cut: u64,
    /// How many times the proof read again for them.
    pub retried: u64,
}

impl Window {
    /// Window `number`, from reading `from` to reading `to`.
    #[must_use]
    pub fn between(number: u64, from: &Reading, to: &Reading) -> Self {
        let grew = |part: fn(&Reading, usize) -> u64| {
            [0, 1].map(|i| part(to, i).saturating_sub(part(from, i)))
        };
        let waited = grew(|r, i| r.waited[i]);
        let dropped = grew(|r, i| r.sums[i].dropped);
        let switched = grew(|r, i| r.sums[i].switched);
        let signed = |ticks: u64| i64::try_from(ticks).unwrap_or(i64::MAX);
        Self {
            number,
            run: grew(|r, i| r.run[i]),
            waited,
            own: grew(|r, i| r.sums[i].own),
            unseen: [0, 1].map(|i| dropped[i].saturating_sub(waited[i])),
            path: [0, 1].map(|i| signed(switched[i]).saturating_sub(signed(waited[i]))),
            stalls: [0, 1].map(|i| dropped[i].saturating_sub(switched[i])),
            long: [
                grew(|r, i| r.sums[i].long),
                grew(|r, i| r.sums[i].long_switched),
            ],
            switches: grew(|r, i| r.switches[i]),
            busy: to.busy.saturating_sub(from.busy),
            cut: u64::from(from.cut) + u64::from(to.cut),
            retried: from.retried.saturating_add(to.retried),
        }
    }

    /// Whether either thread ran unseen for more than a twentieth of its run: half the 10%
    /// clause's tolerance, so that its own measure cannot be judged beside its run (R-F1).
    #[must_use]
    pub fn unseen_too_long(&self) -> bool {
        self.unseen
            .iter()
            .zip(self.run)
            .any(|(&unseen, run)| unseen > run / 20)
    }

    /// Whether each thread's run and wait over the window come to its processor's busy time over it
    /// within `tolerance` ticks, each thread judged by itself (TASKS item 297; owner item 530). Where
    /// the two threads never yield and are pinned to one processor, each is running or ready for the
    /// whole window, and that processor runs no idle time while a thread is ready: every stretch of
    /// its busy time in the window is that thread's run or part of its wait, whoever else ran, the
    /// boot flow included. Both sides are stretches of that processor's own TSC, so a host that
    /// pauses the processor lengthens both alike. A stretch closed into busy time and charged to no
    /// thread's run leaves a run short (the review of TASKS item 103, R-F3), and a wait left open or
    /// closed twice moves a wait. A sum past `u64` is no match.
    #[must_use]
    pub fn runs_and_waits_are_busy(&self, tolerance: u64) -> bool {
        self.run.iter().zip(self.waited).all(|(&run, waited)| {
            run.checked_add(waited)
                .is_some_and(|sum| sum.abs_diff(self.busy) <= tolerance)
        })
    }

    /// Its line in the boot log, of `windows` at most, its times in microseconds of `tsc_hz`
    /// (TASKS item 295): each thread's run and own measure, the steps it left out and those with
    /// a switch, its switches away, and its unseen time split into the switch path's and stalls',
    /// each with its share of the unseen time in percent. The proof prints it after its threads
    /// have stopped, never inside a window: a line on the UART can hold a processor for longer
    /// than a step (TASKS item 73).
    #[must_use]
    pub fn line(&self, windows: u64, tsc_hz: u64) -> String {
        let us = |ticks: u64| micros(i128::from(ticks), tsc_hz);
        let mut line = String::new();
        let _ = write!(
            line,
            "intuence-kernel: scheduler: CPU accounting: window {} of {windows}, in microseconds:",
            self.number
        );
        for i in [0, 1] {
            let unseen = self.unseen[i];
            let path = i128::from(self.path[i]);
            let stalls = i128::from(self.stalls[i]);
            let _ = write!(
                line,
                "{} thread {}: ran {}, its own measure {}, {} steps left out ({} with a switch), {} switches away, unseen {}: the switch path {} ({}%), stalls {} ({}%)",
                if i == 0 { "" } else { ";" },
                i + 1,
                us(self.run[i]),
                us(self.own[i]),
                self.long[0][i],
                self.long[1][i],
                self.switches[i],
                us(unseen),
                micros(path, tsc_hz),
                share(path, unseen),
                us(self.stalls[i]),
                share(stalls, unseen),
            );
        }
        let _ = write!(
            line,
            "; {} of its 2 readings cut at the processor's clock, after {} retries",
            self.cut, self.retried
        );
        line
    }
}

/// Microseconds of `ticks` at `tsc_hz`.
fn micros(ticks: i128, tsc_hz: u64) -> i128 {
    ticks * 1_000_000 / i128::from(tsc_hz.max(1))
}

/// `part` as a share of `whole` in percent; 0 of nothing.
fn share(part: i128, whole: u64) -> i128 {
    if whole == 0 {
        0
    } else {
        part * 100 / i128::from(whole)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A processor on which two spinners take turns of `quantum` ticks, each turn ended by a
    /// switch at the clock. The outgoing spinner's last reading comes `tail` before the switch and
    /// the incoming one's first `head` after it; spinner 0 stalls for `stall` ticks in the middle of
    /// each of its turns, with no switch. A spinner reads its TSC every `every` ticks.
    struct Sim {
        quantum: u64,
        tail: u64,
        head: u64,
        stall: u64,
        // A third context's turn after each spinner's, in ticks, as the boot flow takes on one
        // processor: both spinners wait through it.
        third: u64,
        every: u64,
        bound: u64,
        // Per spinner: its checkpoint, its latest reading, and its own switches away when it last
        // left a step out.
        cp: [Checkpoint; 2],
        last: [u64; 2],
        seen: [u64; 2],
        // The accounts, closed at each switch.
        run: [u64; 2],
        waited: [u64; 2],
        switches: [u64; 2],
        busy: u64,
        // The clock: the last switch, and who has run since it.
        clock: u64,
        running: usize,
    }

    impl Sim {
        fn new(quantum: u64, tail: u64, head: u64, stall: u64) -> Self {
            Self {
                quantum,
                tail,
                head,
                stall,
                third: 0,
                every: 7,
                bound: 2500,
                cp: [Checkpoint::default(); 2],
                last: [0; 2],
                seen: [0; 2],
                run: [0; 2],
                waited: [0; 2],
                switches: [0; 2],
                busy: 0,
                clock: 0,
                running: 0,
            }
        }

        /// Spinner `i` reads its TSC at `now`, as the proof's spinner does.
        fn read(&mut self, i: usize, now: u64) {
            let since = now - self.last[i];
            if since >= self.bound {
                let switched = self.switches[i] != self.seen[i];
                self.seen[i] = self.switches[i];
                self.cp[i] = self.cp[i].after(self.last[i], self.last[i], now, switched);
            }
            self.last[i] = now;
        }

        /// Runs spinner `self.running` for one turn from the clock, then switches at its end.
        fn turn(&mut self) {
            let i = self.running;
            let start = self.clock;
            let end = start + self.quantum;
            // Where the proof's reader made it read on past the clock already, it goes on from there.
            let mut now = (start + self.head).max(self.last[i] + self.every);
            let mut stalled = i != 0 || self.stall == 0;
            while now + self.tail <= end {
                if !stalled && now >= start + self.quantum / 2 {
                    now += self.stall;
                    stalled = true;
                }
                self.read(i, now);
                now += self.every;
            }
            // The switch at `end`: the outgoing one's last reading came at least `tail` before it.
            self.run[i] += end - start;
            self.waited[1 - i] += end - start;
            self.switches[i] += 1;
            self.busy += end - start;
            self.clock = end;
            self.running = 1 - i;
            // The third context's turn: busy time, and a wait for both spinners.
            if self.third > 0 {
                self.busy += self.third;
                self.waited[0] += self.third;
                self.waited[1] += self.third;
                self.clock += self.third;
            }
        }

        /// What the proof reads at the clock, the sums cut there by `cut`.
        fn reading(&self, cut: impl Fn(&Checkpoint, u64, u64) -> Sums) -> Reading {
            Reading {
                run: self.run,
                waited: self.waited,
                switches: self.switches,
                busy: self.busy,
                sums: [0, 1].map(|i| cut(&self.cp[i], self.last[i], self.clock)),
                cut: true,
                retried: 0,
            }
        }

        /// The running spinner reads on for `ticks` past the clock before the proof reads: the
        /// reader comes after the clock, as it does on another processor.
        fn reader_late(&mut self, ticks: u64) {
            let i = self.running;
            let mut now = self.clock + self.head;
            while now <= self.clock + ticks {
                self.read(i, now);
                now += self.every;
            }
        }

        fn start(&mut self) {
            // Spinner 1 reads once and waits; spinner 0 runs first.
            for i in [1, 0] {
                self.last[i] = 1;
                self.cp[i] = Checkpoint::first(1);
            }
            self.clock = 1;
        }

        /// One window of `turns` turns, the proof reading `late[0]` ticks after its first end's
        /// clock and `late[1]` after its last's: a reader on another processor comes after the
        /// clock by however long it happens to.
        fn window(
            &mut self,
            turns: u64,
            late: [u64; 2],
            cut: impl Fn(&Checkpoint, u64, u64) -> Sums,
        ) -> Window {
            self.reader_late(late[0]);
            let from = self.reading(&cut);
            for _ in 0..turns {
                self.turn();
            }
            self.reader_late(late[1]);
            let to = self.reading(&cut);
            Window::between(1, &from, &to)
        }
    }

    fn cut(cp: &Checkpoint, last: u64, clock: u64) -> Sums {
        cp.at(last, clock)
            .expect("the clock is not before the last step left out")
    }

    #[test]
    fn the_sums_are_cut_at_the_clock() {
        // Before any step left out: its own measure is its span since its first reading.
        let first = Checkpoint::first(100);
        assert_eq!(first.at(900, 900).map(|s| s.own), Some(800));
        assert_eq!(first.at(900, 600).map(|s| s.own), Some(500));
        // A step left out from 900 to 5000, switched.
        let cp = first.after(900, 900, 5000, true);
        assert_eq!(
            cp.sums,
            Sums {
                own: 800,
                dropped: 4100,
                switched: 4100,
                long: 1,
                long_switched: 1
            }
        );
        // Not read since the clock: the open step so far is left out and switched.
        let at = cp.at(5200, 6000).unwrap();
        assert_eq!((at.own, at.dropped, at.switched), (1000, 4900, 4900));
        // Read since the clock, which came after the step: own grows to the clock.
        assert_eq!(
            cp.at(5300, 5200).map(|s| (s.own, s.dropped)),
            Some((1000, 4100))
        );
        // The clock inside the step: only the step's part up to it, and the step not yet counted.
        let inside = cp.at(5300, 3000).unwrap();
        assert_eq!(
            inside,
            Sums {
                own: 800,
                dropped: 2100,
                switched: 2100,
                long: 0,
                long_switched: 0
            }
        );
        // The clock before the step began: not known.
        assert_eq!(cp.at(5300, 800), None);
        // A step with no switch leaves `switched` alone.
        let stall = cp.after(5300, 5300, 8300, false).at(8400, 7300).unwrap();
        assert_eq!(
            (stall.dropped, stall.switched, stall.long_switched),
            (4100 + 2000, 4100, 1)
        );
    }

    #[test]
    fn one_cut_point_makes_unseen_the_run_its_measure_missed() {
        // A 10 000-tick turn, a switch path of 120 + 80 ticks, a stall of 3000 ticks in each of
        // spinner 0's turns; the proof reads 6000 ticks after the first clock and 1500 after the
        // last, so that sums read at the reader's moment would cover 4500 ticks fewer than the
        // accounts.
        let mut sim = Sim::new(10_000, 120, 80, 3000);
        sim.start();
        for _ in 0..3 {
            sim.turn();
        }
        let w = sim.window(40, [6000, 1500], cut);
        for i in [0, 1] {
            // Every tick of a window is run or waited, and seen or left out: so what it left out
            // less its waits is exactly what it ran and could not see.
            assert_eq!(w.unseen[i], w.run[i] - w.own[i], "thread {i}: {w:?}");
            assert_eq!(
                i128::from(w.unseen[i]),
                i128::from(w.path[i]) + i128::from(w.stalls[i])
            );
            // 20 turns each: 20 switches, each with the path around it.
            assert_eq!(w.switches[i], 20);
            assert_eq!(w.long[1][i], 20);
            assert!(w.path[i].abs_diff(20 * 200) <= 20 * sim.every, "{w:?}");
        }
        // Spinner 0's stalls, and none for spinner 1.
        assert!(w.stalls[0].abs_diff(20 * 3000) <= 20 * sim.every, "{w:?}");
        assert_eq!(w.stalls[1], 0);
        assert_eq!(w.long[0][0] - w.long[1][0], 20);
    }

    #[test]
    fn the_cut_leaves_the_runs_and_busy_time_as_the_accounts_give_them() {
        // The 1% and busy-time clauses read the accounts alone: the cut moves neither.
        let mut sim = Sim::new(10_000, 120, 80, 0);
        sim.start();
        let w = sim.window(10, [6000, 1500], cut);
        assert_eq!(w.run, [50_000, 50_000]);
        assert_eq!(w.busy, 100_000);
        assert_eq!(w.run[0] + w.run[1], w.busy);
    }

    #[test]
    fn the_line_gives_each_figure_in_microseconds() {
        // 1 GHz: a thousand ticks a microsecond.
        let w = Window {
            number: 2,
            run: [511_000_000, 488_000_000],
            waited: [488_000_000, 511_000_000],
            own: [482_000_000, 433_000_000],
            unseen: [29_000_000, 55_000_000],
            path: [-1_000_000, 4_000_000],
            stalls: [30_000_000, 51_000_000],
            long: [[52, 60], [50, 50]],
            switches: [50, 50],
            busy: 999_000_000,
            cut: 2,
            retried: 1,
        };
        let line = w.line(2, 1_000_000_000);
        assert_eq!(
            line,
            "intuence-kernel: scheduler: CPU accounting: window 2 of 2, in microseconds: \
             thread 1: ran 511000, its own measure 482000, 52 steps left out (50 with a switch), \
             50 switches away, unseen 29000: the switch path -1000 (-3%), stalls 30000 (103%); \
             thread 2: ran 488000, its own measure 433000, 60 steps left out (50 with a switch), \
             50 switches away, unseen 55000: the switch path 4000 (7%), stalls 51000 (92%); \
             2 of its 2 readings cut at the processor's clock, after 1 retries"
        );
        // The serial bytes a window adds, its line's end besides: at most 2 windows a boot.
        assert!(line.len() < 480, "{}", line.len());
        // No word a boot's checks read as a verdict.
        for word in [
            "failed",
            "FAILED",
            "not measured",
            "not run",
            "true",
            "false",
        ] {
            assert!(!line.contains(word), "{word}");
        }
    }

    #[test]
    fn each_one_s_run_and_wait_is_the_busy_time_whoever_else_runs() {
        // One processor: a 10 000-tick turn each, and after each the boot flow's turn of 700
        // ticks, with stalls in spinner 0's turns; the proof reads 6000 ticks after the first clock
        // and 1500 after the last.
        let mut sim = Sim::new(10_000, 120, 80, 3000);
        sim.third = 700;
        sim.start();
        for _ in 0..3 {
            sim.turn();
        }
        let w = sim.window(40, [6000, 1500], cut);
        // Every tick of the window is each one's run or part of its wait: exactly so.
        for i in [0, 1] {
            assert_eq!(w.run[i] + w.waited[i], w.busy, "thread {i}: {w:?}");
        }
        assert!(w.runs_and_waits_are_busy(0), "{w:?}");
        // The two processors' clause, their runs against the busy time, cannot hold here: the boot
        // flow's 40 turns are busy time and neither one's run.
        assert_eq!(w.busy - (w.run[0] + w.run[1]), 40 * 700);
        // Without the boot flow's turns the clause holds all the same.
        let mut alone = Sim::new(10_000, 120, 80, 0);
        alone.start();
        let w = alone.window(10, [6000, 1500], cut);
        assert!(w.runs_and_waits_are_busy(0), "{w:?}");
    }

    #[test]
    fn a_run_or_wait_off_the_busy_time_is_seen_each_thread_by_itself() {
        let w = Window {
            run: [500, 480],
            waited: [480, 500],
            busy: 980,
            ..Window::default()
        };
        assert!(w.runs_and_waits_are_busy(0));
        // A stretch closed into busy time and charged to no thread's run (R-F3): thread 1 short.
        let short = Window {
            run: [500, 470],
            ..w
        };
        assert!(short.runs_and_waits_are_busy(10));
        assert!(!short.runs_and_waits_are_busy(9));
        // A wait counted twice: thread 0 long.
        let long = Window {
            waited: [495, 500],
            ..w
        };
        assert!(!long.runs_and_waits_are_busy(14));
        // One thread short and the other long by as much: their sum matches twice the busy time,
        // and each is judged by itself.
        let both = Window {
            run: [520, 460],
            ..w
        };
        assert_eq!(
            both.run[0] + both.waited[0] + both.run[1] + both.waited[1],
            2 * both.busy
        );
        assert!(!both.runs_and_waits_are_busy(19));
        assert!(both.runs_and_waits_are_busy(20));
        // A sum past u64 is no match.
        let over = Window {
            run: [u64::MAX, 480],
            busy: u64::MAX,
            ..w
        };
        assert!(!over.runs_and_waits_are_busy(0));
    }

    #[test]
    fn unseen_too_long_is_a_twentieth_of_a_run() {
        let mut w = Window {
            run: [1000, 1000],
            unseen: [50, 50],
            ..Window::default()
        };
        assert!(!w.unseen_too_long());
        w.unseen[1] = 51;
        assert!(w.unseen_too_long());
    }
}
