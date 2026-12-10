//! "scheduling classes" (ADR-0020 S12, S13; TASKS item 102), a Report proof, on a processor
//! other than the boot processor (`T`):
//!
//! - **B23's case.** An Interactive thread on `T`, beside a Normal thread there that never
//!   yields, is woken [`WAKES`] times by the boot flow from the boot processor. It passes on its
//!   structure: every wake-up ran, each on `T`. Its time from the wake-up to running is printed
//!   against budget B23's 20 µs, a trend that judges nothing (ADR-0013 R1 (b)). The boot cannot
//!   tell Interactive's preemption from Normal's: a woken thread's pass is usually at or below
//!   the spinner's, so today's rule preempts too, and the boot carries no control for it; the
//!   host test `runqueue::tests::the_wake_up_rule_is_the_woken_thread_s_class_s` does (the
//!   coordinating session's ruling (A) on TASKS item 102). Building the pass order into the boot
//!   would close that.
//! - **A Background thread's share.** A Background thread (level 0, weight 1) and a Normal one
//!   (weight 8) count on `T` for 2 s. It passes if the Background thread ran: never starved
//!   (S12). Its share is printed against its weight's, 111 per mille.
//! - **A move.** A movable Background thread is moved from `T` to another processor, where its
//!   weight, read under that queue's lock, is still Background's: the class travels with it.
//! - **The Refuse case.** A process that never runs is asked for Interactive above its ceiling,
//!   Normal (refused), and for Normal (admitted) ([`Process::admit_class`]).
//!
//! On fewer than two processors taking part it says so and passes (ADR-0013 R6's convention).
//! Nothing here prints an address.
#![forbid(unsafe_code)]

use alloc::vec::Vec;
use core::fmt::Write;
use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use intuence_frame::sync::SpinLock;

use crate::console::Console;
use crate::cpu::{self, CpuIndex};
use crate::process::{BOOT_PROOF_PRINCIPAL, Limits, MemoryLimits, ObjectLimits, Process};
use crate::runqueue::{AboveCeiling, Class, DEFAULT_WEIGHT};
use crate::sched::{self, ThreadRef};
use crate::smp::Online;
use crate::wait::WaitQueue;

/// How many times B23's case wakes its Interactive thread.
const WAKES: u64 = 8;
/// The Background share's run, in seconds.
const SHARE_SECONDS: u64 = 2;
/// How long, in seconds, each wait of the boot flow's may take.
const PATIENCE: u64 = 5;

static STOP: AtomicBool = AtomicBool::new(false);
static ENDED: AtomicU64 = AtomicU64::new(0);
static WAITING: AtomicU64 = AtomicU64::new(0);
static POSTED: AtomicU64 = AtomicU64::new(0);
static TAKEN: AtomicU64 = AtomicU64::new(0);
static ELSEWHERE: AtomicU64 = AtomicU64::new(0);
static RUN_AT: AtomicU64 = AtomicU64::new(0);
static QUEUE: WaitQueue = WaitQueue::new();
static COUNTS: [AtomicU64; 2] = [AtomicU64::new(0), AtomicU64::new(0)];
static MOVER: SpinLock<Option<ThreadRef>> = SpinLock::new(None);

/// A process that never runs, made only to be asked for a class.
const NEVER_RUNS: Limits = Limits {
    handles: 4,
    channels: 0,
    message_bytes: 0,
    debug_calls: false,
    keyboard: false,
    memory: MemoryLimits::NONE,
    objects: ObjectLimits::NONE,
    threads: 0,
};

fn index_now() -> u64 {
    cpu::without_interrupts_here(|here| {
        u64::try_from(cpu::this_cpu(here).index().get()).unwrap_or(u64::MAX - 1)
    })
}

fn end() -> ! {
    sched::finish(|| {
        ENDED.fetch_add(1, Ordering::AcqRel);
    })
}

/// A Normal thread that never yields until the case is over.
extern "sysv64" fn spinner(_: u64) -> ! {
    while !STOP.load(Ordering::Acquire) {
        core::hint::spin_loop();
    }
    end()
}

/// B23's Interactive thread: waits [`WAKES`] times, each time noting when and where it ran.
extern "sysv64" fn interactive(on: u64) -> ! {
    for k in 0..WAKES {
        WAITING.store(k + 1, Ordering::Release);
        let _ = QUEUE.wait_until(|| POSTED.load(Ordering::Acquire) > k);
        RUN_AT.store(crate::time::monotonic_nanos(), Ordering::Release);
        if index_now() != on {
            ELSEWHERE.fetch_add(1, Ordering::Relaxed);
        }
        TAKEN.store(k + 1, Ordering::Release);
    }
    end()
}

/// Counts as long as it runs, in [`COUNTS`]`[i]`.
extern "sysv64" fn counter(i: u64) -> ! {
    if let Some(count) = usize::try_from(i).ok().and_then(|i| COUNTS.get(i)) {
        while !STOP.load(Ordering::Acquire) {
            count.fetch_add(1, Ordering::Relaxed);
        }
    }
    end()
}

/// The movable Background thread: names itself, then yields until the case is over.
extern "sysv64" fn mover(_: u64) -> ! {
    if let Some(me) = sched::current_thread() {
        cpu::without_interrupts(|| *MOVER.lock() = Some(me));
    }
    while !STOP.load(Ordering::Acquire) {
        sched::yield_now();
    }
    end()
}

/// Stops the case's threads and waits for `threads` of them to end.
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

/// B23's case: how many wake-ups ran, how many ran elsewhere than `on`, and each one's time from
/// the wake-up to running, in nanoseconds of the monotonic clock.
fn wake_ups(on: CpuIndex, tsc_hz: u64) -> Option<(u64, u64, Vec<u64>, bool)> {
    let at = u64::try_from(on.get()).ok()?;
    for counter in [&WAITING, &POSTED, &TAKEN, &ELSEWHERE] {
        counter.store(0, Ordering::Release);
    }
    sched::spawn(on, spinner, 0).ok()?;
    sched::spawn_weighted(on, interactive, at, Class::Interactive.default_weight()).ok()?;
    let mut took = Vec::new();
    for k in 0..WAKES {
        sched::yield_until(|| WAITING.load(Ordering::Acquire) > k, tsc_hz, PATIENCE);
        // A tick's time, so that it has blocked and the spinner runs: the boot flow yields, as it
        // cannot sleep.
        let _ = sched::yield_until_away_for(|| false, tsc_hz, tsc_hz / crate::timer::HZ);
        let woken = crate::time::monotonic_nanos();
        POSTED.store(k + 1, Ordering::Release);
        QUEUE.wake_one();
        sched::yield_until(|| TAKEN.load(Ordering::Acquire) > k, tsc_hz, PATIENCE);
        if TAKEN.load(Ordering::Acquire) <= k {
            break;
        }
        took.push(RUN_AT.load(Ordering::Acquire).saturating_sub(woken));
    }
    let ran = TAKEN.load(Ordering::Acquire);
    let elsewhere = ELSEWHERE.load(Ordering::Acquire);
    // The Interactive thread ends after its last wake-up; the spinner when stopped.
    POSTED.store(WAKES, Ordering::Release);
    QUEUE.wake_all();
    Some((ran, elsewhere, took, stop(2, tsc_hz)))
}

/// The Background share: each thread's count, and whether both ended.
fn share(on: CpuIndex, tsc_hz: u64) -> Option<([u64; 2], bool)> {
    for count in &COUNTS {
        count.store(0, Ordering::Release);
    }
    sched::spawn_weighted(on, counter, 0, Class::Background.weight(0)?).ok()?;
    sched::spawn_weighted(on, counter, 1, DEFAULT_WEIGHT).ok()?;
    sched::yield_until(|| false, tsc_hz, SHARE_SECONDS);
    let counts = COUNTS.each_ref().map(|c| c.load(Ordering::Acquire));
    Some((counts, stop(2, tsc_hz)))
}

/// The move: whether the movable Background thread, moved from `from` to `to`, is Background
/// there, and whether it ended.
fn moved(from: CpuIndex, to: CpuIndex, online: &Online, tsc_hz: u64) -> Option<(bool, bool)> {
    cpu::without_interrupts(|| *MOVER.lock() = None);
    sched::spawn(from, spinner, 0).ok()?;
    sched::spawn_movable_weighted(from, mover, 0, Class::Background.default_weight()).ok()?;
    sched::yield_until(
        || cpu::without_interrupts(|| MOVER.lock().is_some()),
        tsc_hz,
        PATIENCE,
    );
    let Some(thread) = cpu::without_interrupts(|| *MOVER.lock()) else {
        return Some((false, stop(2, tsc_hz)));
    };
    sched::yield_until(
        || sched::migrate(thread, to, online).is_ok() || sched::queued_on(thread, to),
        tsc_hz,
        PATIENCE,
    );
    let there = sched::weight_on(thread, to).is_some_and(|w| Class::of(w) == Class::Background);
    Some((there, stop(2, tsc_hz)))
}

/// The Refuse case: refused above the ceiling, and admitted at it.
fn ceiling() -> (bool, bool) {
    match Process::proof(NEVER_RUNS, (0, 0), BOOT_PROOF_PRINCIPAL) {
        Some(process) => (
            process.admit_class(Class::Interactive) == Err(AboveCeiling),
            process.admit_class(Class::Normal) == Ok(Class::Normal),
        ),
        None => (false, false),
    }
}

pub(crate) fn prove(com1: &mut Console, online: &Online, tsc_hz: u64) -> bool {
    let cpus: Vec<CpuIndex> = online
        .cpus()
        .iter()
        .copied()
        .filter(|&cpu| online.takes_part_in_moves(cpu))
        .collect();
    let on = cpus.iter().copied().find(|&c| c != CpuIndex::BOOT);
    let to = on.and_then(|first| cpus.iter().copied().find(|&c| c != first));
    let (Some(on), Some(to)) = (on, to) else {
        let _ = writeln!(
            com1,
            "intuence-kernel: scheduler: classes: needs two processors taking part ({}): not run",
            cpus.len()
        );
        return true;
    };
    let wakes = wake_ups(on, tsc_hz);
    let shares = share(on, tsc_hz);
    let carried = moved(on, to, online, tsc_hz);
    let (refused, admitted) = ceiling();
    let (ran, elsewhere, mut took, woke_ended) = wakes.unwrap_or((0, 0, Vec::new(), false));
    took.sort_unstable();
    let micros = |ns: u64| ns / 1000;
    let median = took.get(took.len() / 2).copied().map_or(0, micros);
    let largest = took.last().copied().map_or(0, micros);
    let ([background, normal], shared_ended) = shares.unwrap_or(([0, 0], false));
    let per_mille = (u128::from(background) * 1000)
        .checked_div(u128::from(background) + u128::from(normal))
        .unwrap_or(0);
    let (still, moved_ended) = carried.unwrap_or((false, false));
    let ok = ran == WAKES
        && elsewhere == 0
        && woke_ended
        && background > 0
        && shared_ended
        && still
        && moved_ended
        && refused
        && admitted;
    let _ = writeln!(
        com1,
        "intuence-kernel: scheduler: classes: an Interactive thread on CPU {} beside a Normal thread there that never yields, woken {WAKES} times from the boot processor: ran {ran}, on another processor {elsewhere}; from the wake-up to running: median {median} us, largest {largest} us (B23's 20 us, a trend, judging nothing; the boot cannot tell Interactive's preemption from Normal's); a Background thread beside a Normal one there for 2 s ran {}, its share {per_mille} per mille (its weight's 111); moved to CPU {}, a Background thread is Background there {still}; a class above its process's ceiling refused {refused}, at it admitted {admitted}; ended {}{}",
        on.get(),
        background > 0,
        to.get(),
        woke_ended && shared_ended && moved_ended,
        if ok { "" } else { ": scheduler failed" }
    );
    ok
}
