//! "CPU accounting" (ADR-0020 S14; TASKS item 103), a Report proof. It reads the accounts only
//! in the kernel: no program reads them until ADR-0011's accounting interface, which S14's rights
//! wait for. Its checks, as the coordinating session ruled on TASKS item 103's Q3:
//!
//! 1. **Every stretch is charged once.** On every processor, its busy time, its idle time and the
//!    running context's open stretch come to its clock less its start. All three are that
//!    processor's own TSC readings, read under its queue's lock, never compared with the reader's
//!    (N10). A switch that forgets to charge (control C103-1) leaves it short.
//! 2. **Each one's wait is the other's run.** Two equal threads that never yield share one
//!    processor `T` (another than the boot processor where there is one) for [`SECONDS`]: each
//!    one's ready-wait comes to the other's run time within 1% of their runs and one tick. Both
//!    sides are stretches of `T`'s own TSC, so a slow host stretches both alike: a descheduled
//!    virtual processor's time is charged to the thread it ran and to the other's wait at once.
//!    And each one's run time comes to its own measure within 10% (ADR-0020 S23's row): the sum
//!    of the steps between its successive TSC readings that are shorter than a quarter of a tick,
//!    each a stretch it ran through, all on `T`, where it is pinned.
//! 3. **Switches are counted by their kind.** Both threads were preempted (involuntary switches);
//!    a third that yields [`YIELDS`] times beside them gave the processor up by its own act at
//!    least that many times.
//! 4. **A move is counted.** With two processors taking part in moves, a movable thread moved
//!    [`MOVES`] times between `T` and the boot processor has that many moves in its account. On
//!    fewer it says so and the check is not run.
//! 5. **B25.** The accounting steps a switch takes (its TSC reading, the clock, a charge, a settle
//!    and a process's compare-and-swap), timed in a loop, printed against budget B25's 20 ns: a
//!    trend that judges nothing (CL55; ADR-0013 R1 (b)).
//!
//! The moved thread's waits across its moves are each one processor's part, as the run queue's
//! host tests hold with clocks far apart (`runqueue::tests::accounting`); the boot runs on
//! processors whose TSCs agree, so it cannot show that. The processes' sums are held by those host
//! tests only: checking them here would need a program in ring 3 (the ruling's Q3). Nothing here
//! prints an address.
#![forbid(unsafe_code)]

use alloc::vec::Vec;
use core::fmt::Write;
use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use origin_frame::sync::SpinLock;

use crate::console::Console;
use crate::cpu::{self, CpuIndex, rdtsc};
use crate::runqueue::{Account, DEFAULT_WEIGHT, Leave, RunQueue};
use crate::sched::{self, ThreadRef};
use crate::smp::Online;

/// How long check 2's threads share their processor, in seconds.
const SECONDS: u64 = 1;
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
/// Check 2's threads' own measures of their run time, by `which`: [`spinner`] writes them.
static OWN: [AtomicU64; 2] = [AtomicU64::new(0), AtomicU64::new(0)];
/// The longest step between two of a spinner's TSC readings that its own measure counts as run:
/// a quarter of a tick, set before the threads start. A longer step is a stretch another context
/// ran, at least the rest of a tick.
static STEP: AtomicU64 = AtomicU64::new(0);
/// Each thread's name, which it writes when it starts.
static NAMES: SpinLock<[Option<ThreadRef>; 4]> = SpinLock::new([None; 4]);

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
/// [`SECOND`]) measure their own run time as they go, in their pinned processor's TSC: the mover's
/// would subtract readings of two processors (N10), so it measures nothing.
extern "sysv64" fn spinner(which: u64) -> ! {
    named(which);
    let own = usize::try_from(which).ok().and_then(|which| OWN.get(which));
    let step = STEP.load(Ordering::Acquire);
    let mut last = rdtsc();
    // Saturating: a sum of steps of one processor's TSC over one proof, which cannot come near it.
    let mut ran: u64 = 0;
    while !STOP.load(Ordering::Acquire) {
        if let Some(own) = own {
            let now = rdtsc();
            let since = now.saturating_sub(last);
            if since < step {
                ran = ran.saturating_add(since);
                own.store(ran, Ordering::Relaxed);
            }
            last = now;
        }
        core::hint::spin_loop();
    }
    end()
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

/// Whether `wait` comes to `run` within 1% of `runs` and one tick of `tsc_hz`.
fn near(wait: u64, run: u64, runs: u64, tsc_hz: u64) -> bool {
    let slack = (runs / 100).saturating_add(tsc_hz / crate::timer::HZ);
    wait.abs_diff(run) <= slack
}

/// Whether `own` comes to `run` within a tenth of `run`.
fn within_a_tenth(own: u64, run: u64) -> bool {
    own.abs_diff(run) <= run / 10
}

/// Milliseconds of `ticks` at `tsc_hz`.
fn millis(ticks: u64, tsc_hz: u64) -> u64 {
    u64::try_from(u128::from(ticks) * 1000 / u128::from(tsc_hz.max(1))).unwrap_or(u64::MAX)
}

/// Check 4: moves the mover between `t` and the boot processor [`MOVES`] times, and returns the
/// moves made and its account's count, where it is.
fn moves(t: CpuIndex, online: &Online, tsc_hz: u64) -> Option<(u64, u64)> {
    sched::spawn_movable(t, spinner, MOVER).ok()?;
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
    let [account] = sched::accounts_on(at, [mover])?;
    Some((made, account.moves))
}

/// B25: the accounting steps of one switch, timed over [`ROUNDS`] rounds, in nanoseconds a round.
fn step_cost(tsc_hz: u64) -> u64 {
    let mut queue: RunQueue = RunQueue::new();
    let _ = queue.push_weighted(0x1000, DEFAULT_WEIGHT, Some(1));
    let mut account = Account::ZERO;
    let sum = AtomicU64::new(0);
    let start = rdtsc();
    for _ in 0..ROUNDS {
        let queue = core::hint::black_box(&mut queue);
        queue.begin(rdtsc());
        let charge = account.charge(queue.last_stretch(), queue.capacity(), Leave::Involuntary);
        let _ = sum.fetch_update(Ordering::Relaxed, Ordering::Relaxed, |was| {
            Some(was.saturating_add(charge.run))
        });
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

/// Stops the proof's threads and waits for `threads` of them to end.
fn stop(threads: u64, tsc_hz: u64) -> bool {
    STOP.store(true, Ordering::Release);
    sched::yield_until(
        || ENDED.load(Ordering::Acquire) >= threads,
        tsc_hz,
        PATIENCE,
    );
    let ended = ENDED.load(Ordering::Acquire) >= threads;
    STOP.store(false, Ordering::Release);
    ENDED.store(0, Ordering::Release);
    ended
}

/// What checks 2 to 4 found on `t`.
struct Found {
    pair: Option<[Account; 2]>,
    /// Check 2's threads' own measures, read just after their accounts.
    own: [u64; 2],
    yielded: Option<Account>,
    moved: Option<(u64, u64)>,
    spawned: u64,
}

fn on(t: CpuIndex, two: bool, online: &Online, tsc_hz: u64) -> Found {
    let mut found = Found {
        pair: None,
        own: [0; 2],
        yielded: None,
        moved: None,
        spawned: 0,
    };
    YIELDED.store(0, Ordering::Release);
    for own in &OWN {
        own.store(0, Ordering::Relaxed);
    }
    STEP.store(tsc_hz / crate::timer::HZ / 4, Ordering::Release);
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
    sched::yield_until(|| false, tsc_hz, SECONDS);
    found.pair = sched::accounts_on(t, [first, second]);
    found.own = OWN.each_ref().map(|own| own.load(Ordering::Relaxed));
    if sched::spawn(t, yielder, YIELDER).is_ok() {
        found.spawned += 1;
        if let Some(yielder) = wait_for_name(YIELDER, tsc_hz) {
            sched::yield_until(
                || YIELDED.load(Ordering::Acquire) >= YIELDS,
                tsc_hz,
                PATIENCE,
            );
            found.yielded = sched::accounts_on(t, [yielder]).map(|[account]| account);
        }
    }
    if two {
        found.moved = moves(t, online, tsc_hz);
        if found.moved.is_some() {
            found.spawned += 1;
        }
    }
    found
}

pub(crate) fn prove(com1: &mut Console, online: &Online, tsc_hz: u64) -> bool {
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
    let measured = found.pair.is_some()
        && within_a_tenth(found.own[0], a.run)
        && within_a_tenth(found.own[1], b.run);
    let preempted = a.involuntary > 0 && b.involuntary > 0;
    let voluntary = found.yielded.map_or(0, |account| account.voluntary);
    let (made, counted) = found.moved.unwrap_or((0, 0));
    let moved_ok = !two || (found.moved.is_some() && made == MOVES && counted == made);
    let ok = whole == cpus.len()
        && shared
        && measured
        && preempted
        && voluntary >= YIELDS
        && moved_ok
        && ended;
    let mut moved_words = alloc::string::String::new();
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
        "origin-kernel: scheduler: CPU accounting: two equal threads on CPU {} for {SECONDS} s: each one's wait the other's run within 1% and a tick {shared} (ran {} and {} ms, waited {} and {} ms), each one's run its own measure within 10% {measured} ({} and {} ms), both preempted {preempted}; a thread that yielded {YIELDS} times gave the processor up {voluntary} times; {moved_words}; every processor's busy, idle and running stretch its clock since its start on {whole} of {}; accounting at a switch {cost} ns (B25's 20 ns, a trend, judging nothing); ended {ended}{}",
        t.get(),
        millis(a.run, tsc_hz),
        millis(b.run, tsc_hz),
        millis(a.waited, tsc_hz),
        millis(b.waited, tsc_hz),
        millis(found.own[0], tsc_hz),
        millis(found.own[1], tsc_hz),
        cpus.len(),
        if ok { "" } else { ": scheduler failed" }
    );
    ok
}
