//! "CPU accounting" (ADR-0020 S14; TASKS item 103), a Report proof. It reads the accounts only
//! in the kernel: no program reads them until ADR-0011's accounting interface, which S14's rights
//! wait for. Its checks, as the coordinating session ruled on TASKS item 103's Q3 and on its
//! review's R-F1 to R-F3:
//!
//! 1. **Every stretch is charged once.** On every processor, its busy time, its idle time and the
//!    running context's open stretch come to its clock less its start. All three are that
//!    processor's own TSC readings, read under its queue's lock, never compared with the reader's
//!    (N10). It holds by construction wherever `RunQueue::account_switch` adds each stretch it
//!    closes to busy or idle time, so it catches only a broken `account_switch` (control C103-1),
//!    not a switch that forgets to charge the thread's record: check 2's third clause does.
//! 2. **Each one's wait is the other's run.** Two equal threads that never yield share one
//!    processor `T` (another than the boot processor where there is one), for a window of
//!    [`SECONDS`] that the proof measures as the difference of two readings, each made in one hold
//!    of `T`'s queue lock with every part still open closed at `T`'s clock: the running thread's
//!    stretch in its run and in `T`'s busy time, and a waiting thread's wait since its stamp. A
//!    reading of the closed parts alone, taken while the boot flow ran on one processor, left out
//!    of the longest waiter's wait the other's last stretch, which a slow host can make far longer
//!    than a tick (TASKS item 103, the coordinating session's finding of 2026-12-07):
//!    - Each one's ready-wait comes to the other's run time within 1% of their runs and one tick,
//!      over their whole lives. Both sides are stretches of `T`'s own TSC, so a slow host stretches
//!      both alike: a descheduled virtual processor's time is charged to the thread it ran and to
//!      the other's wait at once.
//!    - Each one's run time over the window comes to its own measure within 10% (ADR-0020 S23's
//!      row): the sum of the steps between its successive TSC readings that are shorter than a
//!      quarter of a tick, each a stretch it ran through, all on `T`, where it is pinned. A longer
//!      step it leaves out is a wait, or time it ran and could not see: its host took the
//!      processor, or an interrupt held it that long. So its longer steps less its waits are time
//!      unseen, which its run holds and its measure cannot. Where that passes a twentieth of its
//!      run, half the clause's tolerance, the measure's premise does not hold: the window runs
//!      again, once ([`WINDOWS`]), and if it is so again the clause is not measured, neither passed
//!      nor failed (TASKS item 278; the review's R-F1). Each thread's sums are cut at `T`'s clock,
//!      the moment its accounts are read at, so that unseen time is its run less its measure and
//!      nothing of a step still open at the reading (TASKS item 295; `accounting_window`). After
//!      the last window has ended, each window's line gives what each thread left out, split into
//!      the switch path and stalls: figures that judge nothing.
//!    - `T`'s busy time over the window comes to the two threads' runs over it within a tick: a
//!      switch that closes a stretch into busy time and does not charge it to the thread leaves the
//!      runs short (the review's R-F3). On one processor the boot flow shares `T`, and its turns are
//!      busy time and neither thread's run: there, each thread's run and wait over the window come
//!      to `T`'s busy time over it instead, each thread judged by itself, within a tick stated in
//!      nanoseconds ([`TICK_NS`]). Each never yields and is pinned to `T`, so it is running or ready
//!      throughout, and `T` runs no idle time meanwhile: every stretch of the window is its run or
//!      part of its wait, whoever else ran. Both sides are `T`'s own TSC, so a slow host lengthens
//!      both alike. It holds the accounts against one another, as the 1% clause does, not against
//!      the thread's own measure (TASKS item 297; owner item 530).
//! 3. **Switches are counted by their kind.** Both threads were preempted (involuntary switches);
//!    a third that yields [`YIELDS`] times beside them gave the processor up by its own act at
//!    least that many times.
//! 4. **A move is counted.** With two processors taking part in moves, a movable thread moved
//!    [`MOVES`] times between `T` and the boot processor has that many moves in its account. On
//!    fewer it says so and the check is not run.
//! 5. **B25.** The accounting steps a switch takes (its TSC reading, the clock, a charge, a settle
//!    and the process's two sums), timed in a loop, printed against budget B25's 20 ns: a trend
//!    that judges nothing (CL55; ADR-0013 R1 (b)). Nothing contends for the sums in the loop: their
//!    compare-and-swap loops under contention, on words every processor running a process's
//!    threads writes, are not timed, and their cost is unmeasured (CL55).
//!
//! Every thread the proof spawns is counted when its spawn succeeds, and the proof waits for each
//! to end, in any order; one still running at the end of its patience is left told to stop, and
//! the line says so (the review's R-F2).
//!
//! The moved thread's waits across its moves are each one processor's part, as the run queue's
//! host tests hold with clocks far apart (`runqueue::tests::accounting`); the boot runs on
//! processors whose TSCs agree, so it cannot show that. The processes' sums are held by those host
//! tests only, which add through the kernel's own `CpuSums`: checking them here would need a
//! program in ring 3 (the ruling's Q3). Nothing here prints an address.
#![forbid(unsafe_code)]

use alloc::string::String;
use alloc::vec::Vec;
use core::fmt::Write;
use core::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};

use intuence_frame::sync::SpinLock;

use crate::accounting_window::{Checkpoint, Reading, Window};
use crate::console::Console;
use crate::cpu::{self, CpuIndex, rdtsc};
use crate::runqueue::{Account, CpuSums, DEFAULT_WEIGHT, Leave, RunQueue};
use crate::sched::{self, ThreadRef};
use crate::smp::Online;

/// How long each of check 2's windows lasts, in seconds.
const SECONDS: u64 = 1;
/// The most windows check 2 measures: one, and once again where its threads ran unseen for more
/// than a twentieth of a run ([`Window::unseen_too_long`]).
const WINDOWS: u64 = 2;
/// The one-processor clause's tolerance, a tick, in nanoseconds (TASKS item 297; owner item 530).
const TICK_NS: u64 = 1_000_000_000 / crate::timer::HZ;
/// How many times check 3's thread yields.
const YIELDS: u64 = 20;
/// How many times check 4's thread is moved.
const MOVES: u64 = 4;
/// How long, in seconds, each wait of the boot flow's may take.
const PATIENCE: u64 = 5;
/// The rounds of B25's loop.
const ROUNDS: u64 = 4096;

/// The proof's threads, by the argument each is spawned with.
const FIRST: u64 = 0;
const SECOND: u64 = 1;
const YIELDER: u64 = 2;
const MOVER: u64 = 3;

static STOP: AtomicBool = AtomicBool::new(false);
static ENDED: AtomicU64 = AtomicU64::new(0);
static YIELDED: AtomicU64 = AtomicU64::new(0);
/// Check 2's threads' sums as each published them at the last step it left out of its own
/// measure, by `which`: [`spinner`] writes each, and its [`LAST`] reading then, in one hold.
static POINTS: SpinLock<[Checkpoint; 2]> = SpinLock::new([Checkpoint::ZERO; 2]);
/// Check 2's threads' latest TSC readings, by `which`, written at every step.
static LAST: [AtomicU64; 2] = [AtomicU64::new(0), AtomicU64::new(0)];
/// The processor `T` check 2's threads are pinned to, set before they start: each reads its own
/// account there.
static ON: AtomicUsize = AtomicUsize::new(0);
/// How many windows [`Found`] keeps: [`WINDOWS`], a small constant.
const KEPT: usize = WINDOWS as usize;
/// How many times a reading is taken again, a tick apart, for a clock both threads' sums can be cut
/// at.
const RETRIES: u64 = 8;
/// The longest step between two of a spinner's TSC readings that its own measure counts as run:
/// a quarter of a tick, set before the threads start. A longer step is a wait, or a stretch it
/// ran and could not see.
static STEP: AtomicU64 = AtomicU64::new(0);
/// Each thread's name, which it writes when it starts.
static NAMES: SpinLock<[Option<ThreadRef>; 4]> = SpinLock::new([None; 4]);

/// What the proof came to: the boot's verdict records it so (TASKS item 278).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Outcome {
    Passed,
    Failed,
    /// Every check held, but check 2's own measure could not be judged in either window.
    NotMeasured,
}

fn name(which: u64) -> Option<ThreadRef> {
    let which = usize::try_from(which).ok()?;
    cpu::without_interrupts(|| NAMES.lock().get(which).copied().flatten())
}

/// Writes the running thread's name as thread `which`'s.
fn named(which: u64) {
    let (Some(me), Ok(which)) = (sched::current_thread(), usize::try_from(which)) else {
        return;
    };
    cpu::without_interrupts(|| {
        if let Some(slot) = NAMES.lock().get_mut(which) {
            *slot = Some(me);
        }
    });
}

fn end() -> ! {
    sched::finish(|| {
        ENDED.fetch_add(1, Ordering::AcqRel);
    })
}

/// A thread that never yields until the proof is over. Check 2's two (`which` [`FIRST`] and
/// [`SECOND`]) measure their own run time as they go, in their pinned processor's TSC, and sum
/// the steps they leave out of it, noting each such step that held a switch away from it: one over
/// which its own account's count of switches away moved, read at each step it leaves out, whoever
/// ran instead. The mover's would subtract readings of two processors (N10), so it measures
/// nothing.
extern "sysv64" fn spinner(which: u64) -> ! {
    let mine = usize::try_from(which)
        .ok()
        .filter(|&which| which < LAST.len());
    let step = STEP.load(Ordering::Acquire);
    let me = sched::current_thread();
    let on = CpuIndex::new(ON.load(Ordering::Acquire));
    // Its switches away so far, by its own account on `T`.
    let switches = || {
        let (me, on) = me.zip(on)?;
        let ([account], _) = sched::accounts_on(on, [me])?;
        Some(account.voluntary.saturating_add(account.involuntary))
    };
    let mut last = rdtsc();
    let mut point = Checkpoint::first(last);
    if let Some(mine) = mine {
        publish(mine, point, last);
    }
    named(which);
    let mut seen = mine.and_then(|_| switches());
    while !STOP.load(Ordering::Acquire) {
        if let Some(mine) = mine {
            let now = rdtsc();
            if now.saturating_sub(last) < step {
                if let Some(at) = LAST.get(mine) {
                    at.store(now, Ordering::Relaxed);
                }
            } else {
                // Read after the step, so the next step holds the time the reading took.
                let count = switches();
                let switched = count.zip(seen).is_some_and(|(count, seen)| count != seen);
                seen = count;
                point = point.after(last, last, now, switched);
                publish(mine, point, now);
            }
            last = now;
        }
        core::hint::spin_loop();
    }
    end()
}

/// Publishes thread `which`'s checkpoint `point` and its latest reading `last`, in one hold.
fn publish(which: usize, point: Checkpoint, last: u64) {
    cpu::without_interrupts(|| {
        let mut points = POINTS.lock();
        if let (Some(slot), Some(at)) = (points.get_mut(which), LAST.get(which)) {
            *slot = point;
            at.store(last, Ordering::Relaxed);
        }
    });
}

/// Thread `which`'s checkpoint and its latest reading, of one moment.
fn published(which: usize) -> (Checkpoint, u64) {
    cpu::without_interrupts(|| {
        let points = POINTS.lock();
        let point = points.get(which).copied().unwrap_or(Checkpoint::ZERO);
        (
            point,
            LAST.get(which).map_or(0, |at| at.load(Ordering::Relaxed)),
        )
    })
}

/// Check 3's thread: yields until the proof is over, counting its yields.
extern "sysv64" fn yielder(which: u64) -> ! {
    named(which);
    while !STOP.load(Ordering::Acquire) {
        sched::yield_now();
        YIELDED.fetch_add(1, Ordering::AcqRel);
    }
    end()
}

/// Waits until thread `which` has named itself.
fn wait_for_name(which: u64, tsc_hz: u64) -> Option<ThreadRef> {
    sched::yield_until(|| name(which).is_some(), tsc_hz, PATIENCE);
    name(which)
}

/// One tick of `tsc_hz`.
const fn tick(tsc_hz: u64) -> u64 {
    tsc_hz / crate::timer::HZ
}

/// Whether `wait` comes to `run` within 1% of `runs` and one tick of `tsc_hz`.
fn near(wait: u64, run: u64, runs: u64, tsc_hz: u64) -> bool {
    let slack = (runs / 100).saturating_add(tick(tsc_hz));
    wait.abs_diff(run) <= slack
}

/// Whether `own` comes to `run` within a tenth of `run`.
fn within_a_tenth(own: u64, run: u64) -> bool {
    own.abs_diff(run) <= run / 10
}

/// `ns` nanoseconds in ticks of `tsc_hz`.
fn ticks_of(ns: u64, tsc_hz: u64) -> u64 {
    u64::try_from(u128::from(ns) * u128::from(tsc_hz) / 1_000_000_000).unwrap_or(u64::MAX)
}

/// Milliseconds of `ticks` at `tsc_hz`.
fn millis(ticks: u64, tsc_hz: u64) -> u64 {
    u64::try_from(u128::from(ticks) * 1000 / u128::from(tsc_hz.max(1))).unwrap_or(u64::MAX)
}

/// Check 2's two threads and their processor at one moment, `T`'s clock: their accounts and `T`'s
/// busy time, read in one hold of `T`'s queue lock with every part still open closed at the clock
/// (`sched::accounts_on`), and just after it each one's sums cut at that clock
/// ([`Checkpoint::at`]). Where a thread left out a step that began after the clock before its sums
/// were read, they cannot be cut there: the reading is taken again a tick later, up to [`RETRIES`]
/// times, and then the sums as published are taken, as before TASKS item 295, and the window's
/// line says so. With the accounts, for check 2's first clause.
fn reading(t: CpuIndex, pair: [ThreadRef; 2], tsc_hz: u64) -> Option<(Reading, [Account; 2])> {
    let mut retried = 0;
    loop {
        let (accounts, times) = sched::accounts_on(t, pair)?;
        let points = [0, 1].map(published);
        let cut = points.map(|(point, last)| point.at(last, times.clock));
        let sums = match cut {
            [Some(first), Some(second)] => Some([first, second]),
            _ if retried >= RETRIES => None,
            _ => {
                retried += 1;
                let _ = sched::yield_until_away_for(|| false, tsc_hz, tick(tsc_hz));
                continue;
            }
        };
        let reading = Reading {
            run: accounts.map(|account| account.run),
            waited: accounts.map(|account| account.waited),
            switches: accounts.map(|account| account.voluntary.saturating_add(account.involuntary)),
            busy: times.busy,
            sums: sums.unwrap_or(points.map(|(point, last)| point.at_last(last))),
            cut: sums.is_some(),
            retried,
        };
        return Some((reading, accounts));
    }
}

/// Check 4: moves the mover between `t` and the boot processor [`MOVES`] times, and returns the
/// moves made and its account's count, where it is. The mover is counted in `spawned` as soon as
/// its spawn succeeds, whatever comes after (R-F2).
fn moves(t: CpuIndex, online: &Online, tsc_hz: u64, spawned: &mut u64) -> Option<(u64, u64)> {
    sched::spawn_movable(t, spinner, MOVER).ok()?;
    *spawned += 1;
    let mover = wait_for_name(MOVER, tsc_hz)?;
    let mut made = 0;
    let mut at = t;
    for k in 0..MOVES {
        let to = if k % 2 == 0 { CpuIndex::BOOT } else { t };
        let moved = AtomicBool::new(false);
        sched::yield_until(
            || {
                if sched::migrate(mover, to, online).is_ok() {
                    moved.store(true, Ordering::Relaxed);
                }
                moved.load(Ordering::Relaxed)
            },
            tsc_hz,
            PATIENCE,
        );
        if !moved.load(Ordering::Relaxed) {
            break;
        }
        made += 1;
        at = to;
    }
    let ([account], _) = sched::accounts_on(at, [mover])?;
    Some((made, account.moves))
}

/// B25: the accounting steps of one switch, timed over [`ROUNDS`] rounds, in nanoseconds a round.
/// The process's sums are added as the kernel adds them ([`CpuSums::add`]), with nothing
/// contending for them.
fn step_cost(tsc_hz: u64) -> u64 {
    let mut queue: RunQueue = RunQueue::new();
    let _ = queue.push_weighted(0x1000, DEFAULT_WEIGHT, Some(1));
    let mut account = Account::ZERO;
    let sums = CpuSums::new();
    let start = rdtsc();
    for _ in 0..ROUNDS {
        let queue = core::hint::black_box(&mut queue);
        queue.begin(rdtsc());
        let charge = account.charge(queue.last_stretch(), queue.capacity(), Leave::Involuntary);
        core::hint::black_box(&sums).add(charge);
        account.settle(queue.take_owed(1));
        queue.finish();
        core::hint::black_box(&account);
    }
    let ticks = rdtsc().saturating_sub(start);
    u64::try_from(
        u128::from(ticks) * 1_000_000_000 / u128::from(ROUNDS) / u128::from(tsc_hz.max(1)),
    )
    .unwrap_or(u64::MAX)
}

/// Stops the proof's threads and waits for all `threads` of them to end, in whatever order they
/// end: every one was counted when its spawn succeeded, so the count is reached only when the last
/// has ended. One still running at the end of the boot flow's patience is left told to stop
/// (`STOP` stays set), so that it ends when it next runs, and the proof's line says so (R-F2).
fn stop(threads: u64, tsc_hz: u64) -> bool {
    STOP.store(true, Ordering::Release);
    sched::yield_until(
        || ENDED.load(Ordering::Acquire) >= threads,
        tsc_hz,
        PATIENCE,
    );
    let ended = ENDED.load(Ordering::Acquire) >= threads;
    if ended {
        STOP.store(false, Ordering::Release);
        ENDED.store(0, Ordering::Release);
    }
    ended
}

/// What checks 2 to 4 found on `t`.
struct Found {
    /// Check 2's threads' accounts at the end of its last window.
    pair: Option<[Account; 2]>,
    /// Its last window.
    window: Option<Window>,
    /// Each window it measured, for their lines after the proof.
    each: [Option<Window>; KEPT],
    yielded: Option<Account>,
    moved: Option<(u64, u64)>,
    spawned: u64,
}

/// Check 2's windows: one, and once more if either thread ran unseen for too long in it.
fn windows(t: CpuIndex, pair: [ThreadRef; 2], tsc_hz: u64, found: &mut Found) {
    let mut from = reading(t, pair, tsc_hz).map(|(reading, _)| reading);
    for (number, slot) in (1..=WINDOWS).zip(found.each.iter_mut()) {
        let Some(start) = from else {
            return;
        };
        sched::yield_until(|| false, tsc_hz, SECONDS);
        let Some((end, accounts)) = reading(t, pair, tsc_hz) else {
            return;
        };
        let window = Window::between(number, &start, &end);
        found.pair = Some(accounts);
        found.window = Some(window);
        *slot = Some(window);
        if !window.unseen_too_long() {
            return;
        }
        from = Some(end);
    }
}

fn on(t: CpuIndex, two: bool, online: &Online, tsc_hz: u64) -> Found {
    let mut found = Found {
        pair: None,
        window: None,
        each: [None; KEPT],
        yielded: None,
        moved: None,
        spawned: 0,
    };
    YIELDED.store(0, Ordering::Release);
    cpu::without_interrupts(|| *POINTS.lock() = [Checkpoint::ZERO; 2]);
    for last in &LAST {
        last.store(0, Ordering::Relaxed);
    }
    ON.store(t.get(), Ordering::Release);
    STEP.store(tick(tsc_hz) / 4, Ordering::Release);
    cpu::without_interrupts(|| *NAMES.lock() = [None; 4]);
    for which in [FIRST, SECOND] {
        if sched::spawn(t, spinner, which).is_ok() {
            found.spawned += 1;
        }
    }
    let (Some(first), Some(second)) = (wait_for_name(FIRST, tsc_hz), wait_for_name(SECOND, tsc_hz))
    else {
        return found;
    };
    windows(t, [first, second], tsc_hz, &mut found);
    if sched::spawn(t, yielder, YIELDER).is_ok() {
        found.spawned += 1;
        if let Some(yielder) = wait_for_name(YIELDER, tsc_hz) {
            sched::yield_until(
                || YIELDED.load(Ordering::Acquire) >= YIELDS,
                tsc_hz,
                PATIENCE,
            );
            found.yielded = sched::accounts_on(t, [yielder]).map(|([account], _)| account);
        }
    }
    if two {
        found.moved = moves(t, online, tsc_hz, &mut found.spawned);
    }
    found
}

pub(crate) fn prove(com1: &mut Console, online: &Online, tsc_hz: u64) -> Outcome {
    let movers: Vec<CpuIndex> = online
        .cpus()
        .iter()
        .copied()
        .filter(|&cpu| online.takes_part_in_moves(cpu))
        .collect();
    let t = online
        .cpus()
        .iter()
        .copied()
        .find(|&c| c != CpuIndex::BOOT)
        .unwrap_or(CpuIndex::BOOT);
    let two = t != CpuIndex::BOOT && movers.contains(&t) && movers.contains(&CpuIndex::BOOT);
    let found = on(t, two, online, tsc_hz);
    let ended = stop(found.spawned, tsc_hz);
    // Check 1, after every other: each processor's times, read under its own queue's lock.
    let cpus = online.cpus();
    let whole = cpus
        .iter()
        .filter(|&&cpu| sched::times_on(cpu).is_some_and(|times| times.whole()))
        .count();
    let cost = step_cost(tsc_hz);
    let [a, b] = found.pair.unwrap_or([Account::ZERO; 2]);
    let runs = a.run.saturating_add(b.run);
    let shared = found.pair.is_some()
        && a.run > 0
        && b.run > 0
        && near(a.waited, b.run, runs, tsc_hz)
        && near(b.waited, a.run, runs, tsc_hz);
    let window = found.window;
    // The second clause: not judged where either thread ran unseen too long in its last window.
    let unmeasured = window.is_some_and(|w| w.unseen_too_long());
    let measured = window.is_some_and(|w| {
        w.own
            .iter()
            .zip(w.run)
            .all(|(&own, run)| within_a_tenth(own, run))
    });
    // The third, on a processor of the two threads' own: their runs against its busy time. On the
    // boot processor, which the boot flow shares, each one's run and wait against it, each thread
    // by itself (TASKS item 297; owner item 530).
    let alone = t != CpuIndex::BOOT;
    let window_runs = window.map_or(0, |w| w.run[0].saturating_add(w.run[1]));
    let busy_ok = if alone {
        window.is_some_and(|w| w.busy.abs_diff(window_runs) <= tick(tsc_hz))
    } else {
        window.is_some_and(|w| w.runs_and_waits_are_busy(ticks_of(TICK_NS, tsc_hz)))
    };
    let preempted = a.involuntary > 0 && b.involuntary > 0;
    let voluntary = found.yielded.map_or(0, |account| account.voluntary);
    let (made, counted) = found.moved.unwrap_or((0, 0));
    let moved_ok = !two || (found.moved.is_some() && made == MOVES && counted == made);
    let held = whole == cpus.len()
        && shared
        && window.is_some()
        && (unmeasured || measured)
        && busy_ok
        && preempted
        && voluntary >= YIELDS
        && moved_ok
        && ended;
    let outcome = match (held, unmeasured) {
        (false, _) => Outcome::Failed,
        (true, true) => Outcome::NotMeasured,
        (true, false) => Outcome::Passed,
    };
    let w = window.unwrap_or_default();
    let ms = |ticks: u64| millis(ticks, tsc_hz);
    let mut busy_words = String::new();
    if alone {
        let _ = write!(
            busy_words,
            "its processor's busy time in that window their runs within a tick {busy_ok} ({} and {} ms)",
            ms(w.busy),
            ms(window_runs)
        );
    } else {
        let [first, second] = [0, 1].map(|i| ms(w.run[i].saturating_add(w.waited[i])));
        let _ = write!(
            busy_words,
            "its processor's busy time in that window each one's run and wait within a tick ({TICK_NS} ns) {busy_ok} ({first} and {second} ms of {} ms)",
            ms(w.busy)
        );
    }
    let mut moved_words = String::new();
    if two {
        let _ = write!(moved_words, "moved {made} times, counted {counted}");
    } else {
        let _ = write!(
            moved_words,
            "moves need two processors taking part ({}): not run",
            movers.len()
        );
    }
    let _ = writeln!(
        com1,
        "intuence-kernel: scheduler: CPU accounting: two equal threads on CPU {} for {SECONDS} s: each one's wait the other's run within 1% and a tick {shared} (ran {} and {} ms, waited {} and {} ms), each one's run its own measure within 10% {} ({} and {} ms of {} and {} ms in window {} of {WINDOWS}, time it ran unseen {} and {} ms, at most a twentieth of its run), {busy_words}, both preempted {preempted}; a thread that yielded {YIELDS} times gave the processor up {voluntary} times; {moved_words}; every processor's busy, idle and running stretch its clock since its start on {whole} of {}; accounting at a switch {cost} ns (B25's 20 ns, a trend, judging nothing); ended {ended}{}{}",
        t.get(),
        ms(a.run),
        ms(b.run),
        ms(a.waited),
        ms(b.waited),
        if unmeasured {
            "not measured"
        } else if measured {
            "true"
        } else {
            "false"
        },
        ms(w.own[0]),
        ms(w.own[1]),
        ms(w.run[0]),
        ms(w.run[1]),
        w.number,
        ms(w.unseen[0]),
        ms(w.unseen[1]),
        cpus.len(),
        if ended {
            ""
        } else {
            " (a thread of the proof's still runs, told to stop and left so)"
        },
        match outcome {
            Outcome::Passed => "",
            Outcome::Failed => ": scheduler failed",
            Outcome::NotMeasured => ": CPU accounting not measured",
        }
    );
    // Each window's figures, now that the measurement has ended (TASKS item 295).
    for window in found.each.iter().flatten() {
        let _ = writeln!(com1, "{}", window.line(WINDOWS, tsc_hz));
    }
    outcome
}
