//! "load balancing" (Report; TASKS item 98, the coordinating session's ruling R2 on its diagnostic
//! round, 2026-11-25): what the idle pull, the idle kick and the ask (ADR-0020 S7.1, S7.2 and
//! Amendment 1), and the periodic pull (S7.3; TASKS item 99), do with threads declared for
//! balancing, on whatever machine the kernel boots. It runs after the migration proofs, whose
//! pulled phases hold the balancer's bounds.
//!
//! Nine cases, each with threads declared for balancing (`sched::spawn_balanced` for spread and
//! each held two, which share threads, and `sched::affinity::spawn_balanced_in` for the others, so
//! that their threads start where the case needs them: TASKS item 194's review, R194-3), each ended
//! and reaped before the next. Each ends held, failed or not run, and its line says why it was not
//! run; the verdict names each so, and a case not run never counts as a judged pass (the
//! coordinating session's ruling R99-1 on TASKS item 99's review):
//!
//! - **Spread.** Threads that never yield, started on the first processor that takes part: two
//!   for each such processor, as many as its queue holds at a time. **Condition:** every
//!   processor that takes part holds one, judged only once every thread spawned is counted on some
//!   processor (a thread in the middle of a move is on none), within [`PATIENCE`]. Reported: how
//!   long that took, how they lie then and after [`SHARE_SECONDS`], and each thread's share of a
//!   processor.
//! - **Each held two** (TASKS item 99; the plan's "each held two", budget B24), the spread's
//!   threads from there on. **Conditions,** within [`PATIENCE`] of when every processor held one:
//!   every processor that takes part holds a number of them within one of their mean, and no two
//!   processors other than the boot processor hold more than one apart (R99-2, narrowed by the
//!   ruling D1 on the delta review). Neither counts the boot flow. And the boot processor, its boot
//!   flow counted, holds no more than one above the most any other processor holds: with at least
//!   N + 2 threads on N processors, another holds two whenever it does, so the bound is never
//!   inside its short window (`balance::held_two`, host-tested). With equal weights and equal
//!   capacity that is S7.3's resting state away from the boot processor: two each, or one or two
//!   on the large machines, where the queue's room started fewer. Whether the boot processor gives
//!   up its last case thread is not judged: that thread is cold only in a short window after every second of its
//!   ticks, between the boot flow's yields (R98-1's shape), so a condition on it would pass or
//!   fail by timing; within one of the mean lets it hold one above the others. Its count is
//!   printed with and without the boot flow, a trend. No processor is
//!   idle by then, so only the periodic pull can even busy ones out. Judged only where every
//!   processor that takes part has the same capacity at its start and at its end, since S7.3
//!   evens out load scaled by capacity and the case counts threads (R99-1): otherwise not run.
//!   Reported: how long it took (B24's 100 ms, a trend), how they lie then, and the capacities.
//! - **Two alone** (three or more processors take part; TASKS item 148). Two such threads on the
//!   second processor that takes part, spawned with that processor as their hard affinity, so that
//!   both run there and no pull takes either; once both have started, the boot flow widens both
//!   affinities to any processor, in place, which sends nothing. **Conditions:** both were held
//!   there at the widening, both widenings were in place, another processor takes one within
//!   [`PATIENCE`], and the second processor's queue took at least one ask (ADR-0020 Amendment 1)
//!   between the widening and the end. The case only the ask makes pass: the two alternate at every
//!   tick (equal strides, ties going round), so the only waiting one is always the one its tick has
//!   just switched out, which the tick's kick leaves out and which is in its table's leaving
//!   record, unpublished; an idle processor's pass finds it so, the periodic pull takes only a
//!   published thread judged cold and sends no ask, and only a reschedule upcall on that processor
//!   publishes it and kicks. At this point of the boot no device is bound and that processor holds
//!   no other thread, so only an ask brings one, and a pass by any other path fails the case. A
//!   later thread or device on that processor whose upcall published the waiting one first would
//!   make a correct kernel fail it, not pass a wrong one. Reported: how long it took, the asks
//!   taken, and the asks held back. **Not run** where no processor with a capacity, but the boot
//!   processor, shares the two threads' last-level cache: beyond it, the waiting one is always
//!   judged cache-hot, and nothing takes it today, the ask included (R98-1, ADR-0020 S7's dated
//!   note; TASKS item 148's F3). Each of QEMU's machines with three or more processors has one: the
//!   two-package machine's PPTT gives each package a last-level cache, and the others report none,
//!   so each package counts as sharing one. Before item 148 the threads pinned themselves only when
//!   they first ran, so a kick at the processor's first tick could hand one to an idle processor
//!   before it ever ran there (item 148's F1).
//! - **Kick.** A thread that never yields, on the first processor that takes part, wakes [`WAKEES`]
//!   threads declared for balancing, one at a time, [`BETWEEN_WAKES`] apart. Each wakee is spawned
//!   with that processor alone as its hard affinity, and blocks there; once every wakee has
//!   blocked, the boot flow widens each to any processor in place, which sends nothing. So every
//!   wake-up is made on the waker's processor, and each boot judges all of them, whenever the
//!   processors run (TASKS item 194). Each wake-up waits at least [`BETWEEN_WAKES`] after the last,
//!   then until every wakee it has woken has ended, then for its processor's next tick, found by
//!   reading that queue's tick mark on its own counter, and wakes at least a tenth and at most half
//!   of a period after it ([`after_next_tick`], TASKS item 207; its review's R207-1 and R207-2).
//!   So the kicked processor has at least half a period, less the moment from the waker's last
//!   reading to the wake-up, before that processor's next tick could run the woken thread there
//!   first. And each wake-up is in a tick of its own: a wake-up sends no kick once its processor
//!   has sent its one balancing interrupt for that tick, and the tick before it sends none of its
//!   own, since no thread declared for balancing waits there once every woken one has ended.
//!   Before item 207 the wake-ups were spaced by the monotonic clock alone,
//!   three periods apart, so each kept the phase the first had against that processor's tick, and
//!   where that phase fell within the kicked processor's wake-up latency before the tick, every
//!   wake-up was run there by the tick first (CI run 46290352827); and a processor held without a
//!   tick could have put two wake-ups in one tick (item 194's review, R194-1). Before item 194 a
//!   wakee was spawned unpinned and pinned itself when it first ran, so a spawn's own kick could
//!   let an idle processor take it first, and how many the case judged rested on the boot
//!   processor's timing: none, once, on the 67-processor machine (TASKS item 99's gates).
//!   **Conditions:** every wakee blocked on the waker's processor and was widened in place; every
//!   wake-up sends its kick (`pull::made_ready_here`: the kicks at wake-ups, counted from when
//!   every wakee has blocked and been widened, equal them); and at least one of their threads ran
//!   on another processor; and every wake-up was placed, at the waker's last reading before it,
//!   at least a tenth and at most half of a period after that processor's tick, in its TSC ticks,
//!   by a window of the verdict's own (`phase::placed`; TASKS item 213). That is the case's own
//!   precondition, a decision the proof's code makes, so a correct waker cannot fail it (ADR-0013
//!   R1 (b)); it refuses a waker that wakes at the wrong phase, as before item 207. Reported
//!   beside them: how many ran elsewhere (judged only as at least one), and, judged by nothing,
//!   from each wake-up to its thread running, on the monotonic clock (budget B21's path); each
//!   wake-up's offset (TASKS item 207); where each wake-up ended against that tick, on the waker's
//!   own counter read with no lock, so that the report does not touch the kick it reports on: the
//!   largest offset, and how many ended past half a period and how many a period or more after the
//!   recorded tick, since nothing bounds the moment from the reading to the wake-up (TASKS item
//!   213; its review's R213-1); and where each wakee ran.
//!
//! The cases of a pair (TASKS item 99, ADR-0020 S7.3; the coordinating session's rulings Q1 and
//! Q8 on its contract, and (b) on its round's stop, 2026-11-28; and R99-1 to R99-7 on its review).
//! Each needs three processors taking part and runs on two of them, `a` and `b` ([`pair`]),
//! neither of them the boot processor, which runs the boot flow: the boot context cannot sleep or
//! block (`RunQueue::sleep` refuses it), and the boot processor never makes an idle pass. It does
//! make periodic pulls, its census counting the boot flow (R99-3): it may look at `a`, and finds
//! only threads outside their affinity there. `a` is the second processor that takes part, and
//! `b` the first of the others reached at `a`'s widest level or at its narrowest, as the case
//! says. The case's threads have the hard affinity `{a, b}`, so no other processor takes one, and
//! neither of the pair is ever idle once `b`'s thread runs, which never yields and is spawned
//! first: a move between them is a periodic pull's. Each is judged only where `a` and `b` have the
//! same capacity at its start and at its end (R99-1), and is otherwise not run. On a machine of
//! two processors each is not run; there, "each held two" is the periodic pull's only case.
//!
//! - **Uneven by two.** Three threads on `a` and one on `b`, where `b` is reached at `a`'s widest
//!   level: in another NUMA node where the machine has two, so a move is made at the node level,
//!   past one and a half times the weight, on its 16-tick period. **Condition:** each of the two
//!   holds two, within [`PATIENCE`], and the periodic pull made a move meanwhile. Reported: how long
//!   it took, and the shares over [`SHARE_SECONDS`] after it, a trend.
//! - **Beside idle processors** (the case the ruling (b) asked for). As uneven by two, with `b`
//!   the nearest: every other processor that takes part, the boot processor aside, is idle and no
//!   thread's affinity allows it, so its idle passes find only threads their hard affinity keeps
//!   out, and an idle processor holds the periodic pull back only while its passes meet a thread
//!   refused as cache-hot (`sched::pull`, "The hold"). **Condition:** as uneven by two's. Not run
//!   where no processor but the boot processor stands beside the pair (three processors).
//!   Reported: how many processors are idle beside the pair, how many of them share no last-level
//!   cache with it, and the ticks held back meanwhile.
//! - **Uneven by one** (the plan's "3 threads on 2 processors"). Two threads on `a` and one on
//!   `b`, the nearest, so the level's period is one tick and its threshold, where it crosses no
//!   node, the weight itself. **Condition:** over [`SHARE_SECONDS`], no thread moved between them,
//!   and the periodic pull found no victim worth a look anywhere (R99-5): every thread here weighs
//!   8, and the difference is one thread's weight, which S7.3's rule neither moves nor looks at
//!   (S7's note of 2026-11-28: fairness holds to within one thread's weight). A pair's waiting
//!   thread is never judged cold (R98-1), so without the second condition a wrong threshold would
//!   pass. Reported: the shares, a trend, about 500, 500 and 1000 per mille.
//! - **Three and two.** Three threads started on `a` while `b`, the nearest, is idle, so that `b`'s
//!   idle pull takes one, and then two more on `b`: they lie two and three, a difference of one
//!   weight again, now with a waiting thread on `b` judged cold at each of its ticks, so that
//!   S7.3's rule alone keeps the pair as it is. Uneven by one cannot show the rule since R99-2:
//!   its pair's waiting thread is never cold, and the cold bit keeps every look away.
//!   **Condition:** over [`SHARE_SECONDS`], no thread moved between them, and they lie two and
//!   three at its start and its end. Looks are not judged: the boot processor, running only the boot
//!   flow, may look at `b`, and finds only threads outside their affinity.
//! - **Hot only** (R99-7). Three threads on `a` that yield at once, again and again, and one that
//!   never yields on `b`, the nearest. Every thread on `a` ran within the cache-hot window at each
//!   of `a`'s ticks, so none is judged cold, and the periodic pull may take none. **Condition:**
//!   no periodic pull of a cache-hot thread over [`SHARE_SECONDS`]. With all three of the periodic
//!   pull's cold checks taken out (the published word's cold bit, the screen's and `pick`'s),
//!   `b` takes one.
//!
//! The verdict also requires that no periodic pull since the boot took a cache-hot thread
//! (`pull::PERIODIC`'s `hot_taken`; S10: "periodic pulls take threads that are not"), and that the
//! migration proofs gave the periodic pull back (`pull::periodic_withheld`, R99-4).
//!
//! With fewer than two processors taking part, or with moves withdrawn, it says so and passes. A
//! failure ends its line ": scheduler failed", as the migration proofs' do; no machine forgives it.
#![forbid(unsafe_code)]

use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::fmt::Write;
use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use origin_frame::sync::SpinLock;

use crate::console::Console;
use crate::cpu::{self, CpuIndex, rdtsc};
use crate::sched::{self, ThreadRef, affinity, pull};
use crate::smp::Online;
use crate::wait::WaitQueue;

// The kick case's placement: the waker's window and the verdict's own, a file of its own that
// imports nothing, which the library's host tests also compile (TASKS item 213; the coordinating
// session's ruling Q4 on its contract).
#[path = "balance_proof/phase.rs"]
mod phase;

/// Threads the kick case wakes.
const WAKEES: usize = 8;
/// How long each case may wait for what it requires, in seconds: a budget, not a bound (ADR-0013
/// R1 (b)). Each wait ends as soon as it holds.
const PATIENCE: u64 = 30;
/// How long shares are measured, in seconds.
const SHARE_SECONDS: u64 = 2;
/// A step of a thread's own clock longer than this many microseconds is time it did not run.
const STEP_MICROS: u64 = 3000;
/// Between two wake-ups of the kick case, in nanoseconds, at least: three ticks. Each wake-up then
/// waits for its processor's next tick, and [`phase::AFTER_TICK`] after it (TASKS item 207).
const BETWEEN_WAKES: u64 = 30_000_000;
/// How often, in nanoseconds of the monotonic clock, the waker reads its processor's tick mark
/// until the next tick: about every twentieth of a period.
const POLL_NANOS: u64 = 1_000_000_000 / crate::timer::HZ / 20;
/// How often it reads it after that tick, until [`phase::AFTER_TICK`]'s share of a period has
/// passed: about every hundredth of a period (its review's R207-4).
const POLL_FINE_NANOS: u64 = 1_000_000_000 / crate::timer::HZ / 100;

/// One thread of a case.
struct Thread {
    name: SpinLock<Option<ThreadRef>>,
    /// TSC ticks it saw itself run, each step measured on one processor.
    ran: AtomicU64,
    /// How often it saw itself on another processor.
    moved: AtomicU64,
    /// Kick: where it waits, the processor index plus 1 it blocked on, whether it was woken, when
    /// (monotonic nanoseconds), and what it found when it ran: the monotonic time and the processor
    /// index plus 1.
    queue: WaitQueue,
    parked_on: AtomicU64,
    woken: AtomicBool,
    woken_at: AtomicU64,
    ran_at: AtomicU64,
    ran_on: AtomicU64,
    /// Kick: the TSC ticks from the waker's processor's latest tick to the waker's last reading
    /// before this wakee's wake-up, both on that processor's own counter, or 0 if it was not woken
    /// so (TASKS item 207). A tick between that reading and the wake-up is not shown.
    offset: AtomicU64,
    /// Kick: the TSC ticks from that same tick's mark to the waker's own counter just after the
    /// wake-up, read with no lock (TASKS item 213, reported and judged by nothing; its review's
    /// R213-1).
    end: AtomicU64,
}

impl Thread {
    fn new() -> Self {
        Self {
            name: SpinLock::new(None),
            ran: AtomicU64::new(0),
            moved: AtomicU64::new(0),
            queue: WaitQueue::new(),
            parked_on: AtomicU64::new(0),
            woken: AtomicBool::new(false),
            woken_at: AtomicU64::new(0),
            ran_at: AtomicU64::new(0),
            ran_on: AtomicU64::new(0),
            offset: AtomicU64::new(0),
            end: AtomicU64::new(0),
        }
    }

    fn name(&self) -> Option<ThreadRef> {
        cpu::without_interrupts(|| *self.name.lock())
    }
}

/// What a case's threads share with the boot flow, through [`SHARED`].
struct Shared {
    stop: AtomicBool,
    threads: Vec<Thread>,
    started: AtomicU64,
    ended: AtomicU64,
    /// Kick: wakees about to block.
    parked: AtomicU64,
    /// A step longer than this, in TSC ticks, is not counted as run.
    step: u64,
    /// One period of the timer, in TSC ticks.
    tick: u64,
}

static SHARED: SpinLock<Option<Arc<Shared>>> = SpinLock::new(None);

fn shared() -> Option<Arc<Shared>> {
    cpu::without_interrupts(|| SHARED.lock().clone())
}

fn set_shared(value: Option<Arc<Shared>>) {
    cpu::without_interrupts(|| *SHARED.lock() = value);
}

fn new_shared(threads: usize, tsc_hz: u64) -> Arc<Shared> {
    let shared = Arc::new(Shared {
        stop: AtomicBool::new(false),
        threads: (0..threads).map(|_| Thread::new()).collect(),
        started: AtomicU64::new(0),
        ended: AtomicU64::new(0),
        parked: AtomicU64::new(0),
        step: (tsc_hz / 1_000_000).max(1) * STEP_MICROS,
        tick: tsc_hz / crate::timer::HZ,
    });
    set_shared(Some(Arc::clone(&shared)));
    shared
}

/// This processor's index and its TSC, read together, so that both are one processor's.
fn here_and_now() -> (u64, u64) {
    cpu::without_interrupts_here(|here| {
        (
            u64::try_from(cpu::this_cpu(here).index().get()).unwrap_or(u64::MAX - 1),
            rdtsc(),
        )
    })
}

/// Runs until told to stop, adding up the time it sees itself run: only steps between two
/// readings on one processor, so no two processors' counters are subtracted (N10).
fn hog_until_stop(shared: &Shared, me: &Thread) {
    let (mut cpu, mut last) = here_and_now();
    while !shared.stop.load(Ordering::Relaxed) {
        let (at, now) = here_and_now();
        if at == cpu {
            let step = now.wrapping_sub(last);
            if step < shared.step {
                me.ran.fetch_add(step, Ordering::Relaxed);
            }
        } else {
            me.moved.fetch_add(1, Ordering::Relaxed);
            cpu = at;
        }
        last = now;
        core::hint::spin_loop();
    }
}

/// A thread that never yields. It counts itself started when it first runs; in the two-alone case
/// its hard affinity, not a pin, keeps it on its processor until the boot flow widens it.
extern "sysv64" fn hog(index: u64) -> ! {
    let Some(shared) = shared() else {
        sched::finish(|| {});
    };
    let Some(me) = shared
        .threads
        .get(usize::try_from(index).unwrap_or(usize::MAX))
    else {
        sched::finish(|| {});
    };
    let named = sched::current_thread();
    cpu::without_interrupts(|| *me.name.lock() = named);
    shared.started.fetch_add(1, Ordering::AcqRel);
    hog_until_stop(&shared, me);
    sched::finish(move || {
        shared.ended.fetch_add(1, Ordering::AcqRel);
        drop(shared);
    })
}

/// The kick case's wakee: it records its name and the processor it blocks on, and blocks there.
///
/// Nothing can switch it out or move it between counting itself parked and its block (TASKS item
/// 194; the coordinating session's ruling Q3 on its contract; its review's R194-2). It counts
/// itself parked and blocks inside one section with interrupts off, so nothing switches it out
/// there, and every mover takes only a thread that is ready, not one running. Its hard affinity is
/// the waker's processor alone until the boot flow widens it, so that is the processor it runs on
/// and blocks on. And the boot flow, which reads the count before it widens any wakee, runs on the
/// boot processor, the first that takes part on every machine here, so no widening lands inside the
/// section; one that did would store a value and move nothing.
extern "sysv64" fn wakee(index: u64) -> ! {
    let Some(shared) = shared() else {
        sched::finish(|| {});
    };
    let Some(me) = shared
        .threads
        .get(usize::try_from(index).unwrap_or(usize::MAX))
    else {
        sched::finish(|| {});
    };
    let named = sched::current_thread();
    cpu::without_interrupts(|| *me.name.lock() = named);
    shared.started.fetch_add(1, Ordering::AcqRel);
    cpu::without_interrupts(|| {
        me.parked_on
            .store(here_and_now().0.saturating_add(1), Ordering::Release);
        shared.parked.fetch_add(1, Ordering::AcqRel);
        me.queue.wait_until(|| me.woken.load(Ordering::Acquire));
        me.ran_at
            .store(crate::time::monotonic_nanos(), Ordering::Release);
    });
    me.ran_on
        .store(here_and_now().0.saturating_add(1), Ordering::Release);
    sched::finish(move || {
        shared.ended.fetch_add(1, Ordering::AcqRel);
        drop(shared);
    })
}

/// Spins for `nanos` of the monotonic clock, or until the case is told to stop.
fn wait(shared: &Shared, nanos: u64) {
    let until = crate::time::monotonic_nanos().saturating_add(nanos);
    while crate::time::monotonic_nanos() < until && !shared.stop.load(Ordering::Relaxed) {
        core::hint::spin_loop();
    }
}

/// The kick case's waker's wait for its own processor's next tick, then until at least a period
/// divided by [`phase::AFTER_TICK`] and at most a period divided by [`phase::AT_MOST`] has passed
/// since it ([`phase::waker_window`]; TASKS item 207; the coordinating session's rulings Q1 to Q3
/// on its contract; its review's R207-1). A reading already past the most since the latest tick,
/// as when the processor was held, waits for the tick after it instead. It reads that tick's mark
/// and its own TSC together (`sched::last_tick_here`), so every figure is one processor's (N10);
/// the waits between readings are on the monotonic clock. It returns that tick's mark and the TSC
/// ticks from it to its last reading, or `(0, 0)` if the case was told to stop.
///
/// The mark is the TSC at the start of that tick's balanced step, after the interrupt's delivery
/// and the periodic pull, so the margin before the next tick is that much less. The mark is set at
/// each tick of a queue holding a thread declared for balancing, and the waker's processor holds
/// one while any wakee is still blocked there, as one is at each wake-up. The waker calls this
/// only once every wakee it has woken has ended, so no woken thread waits on that processor while
/// it runs, and the queue lock it takes is never the one a kicked processor's pass meets while a
/// woken thread waits there (its review's R207-2).
fn after_next_tick(shared: &Shared) -> (u64, u64) {
    let (after, latest) = phase::waker_window(shared.tick);
    let (mut before, _) = sched::last_tick_here();
    loop {
        if shared.stop.load(Ordering::Relaxed) {
            return (0, 0);
        }
        let (mark, now) = sched::last_tick_here();
        if mark == before {
            wait(shared, POLL_NANOS);
            continue;
        }
        let since = now.wrapping_sub(mark);
        if since > latest {
            // Held past half a period since that tick: wait for the next one.
            before = mark;
            continue;
        }
        if since >= after {
            return (mark, since);
        }
        wait(shared, POLL_FINE_NANOS);
    }
}

/// The kick case's waker: never yields, and wakes each wakee in turn, once every wakee it has
/// woken has ended, each at least a tenth and at most half of a period after its processor's tick
/// ([`after_next_tick`]).
extern "sysv64" fn waker(_: u64) -> ! {
    let Some(shared) = shared() else {
        sched::finish(|| {});
    };
    shared.started.fetch_add(1, Ordering::AcqRel);
    for (woken, thread) in shared.threads.iter().take(WAKEES).enumerate() {
        wait(&shared, BETWEEN_WAKES);
        // Every wakee woken so far has ended, so none waits here at the tick this one follows
        // (its review's R207-2). Only wakees end before the waker does. A wait ended by `stop`
        // means the case's time ran out with a woken wakee not yet ended, and the case then fails
        // on `all_ran` already.
        let woken = u64::try_from(woken).unwrap_or(u64::MAX);
        while shared.ended.load(Ordering::Acquire) < woken && !shared.stop.load(Ordering::Relaxed) {
            wait(&shared, POLL_NANOS);
        }
        let (mark, offset) = after_next_tick(&shared);
        thread.offset.store(offset, Ordering::Release);
        thread
            .woken_at
            .store(crate::time::monotonic_nanos(), Ordering::Release);
        thread.woken.store(true, Ordering::Release);
        thread.queue.wake_one();
        // Where the wake-up ended, on the same counter (TASKS item 213, judged by nothing): the
        // reading above is what the verdict checks, and nothing bounds the moment after it. Read
        // with no lock: the woken wakee waits on this processor's queue now, and the kicked
        // processor's one try for that queue's lock must not meet the waker (its review's
        // R213-1; item 207's R207-2). The waker is pinned here (`sched::spawn`), so both readings
        // are this processor's counter (N10).
        let (_, now) = here_and_now();
        thread.end.store(now.wrapping_sub(mark), Ordering::Release);
    }
    while !shared.stop.load(Ordering::Relaxed) {
        core::hint::spin_loop();
    }
    sched::finish(move || {
        shared.ended.fetch_add(1, Ordering::AcqRel);
        drop(shared);
    })
}

/// The balancer's counts a case reads twice, for what happened in between.
#[derive(Clone, Copy, Default)]
struct Counted {
    pulls: u64,
    pulls_hot: u64,
    contended: u64,
    kicks_tick: u64,
    kicks_upcall: u64,
    kicks_here: u64,
    over_rate: u64,
    nobody_idle: u64,
    asks: u64,
}

fn counted() -> Counted {
    let c = &pull::COUNTS;
    let r = |a: &AtomicU64| a.load(Ordering::Relaxed);
    Counted {
        pulls: r(&c.pulls),
        pulls_hot: r(&c.pulls_hot),
        contended: r(&c.contended),
        kicks_tick: r(&c.kicks_tick),
        kicks_upcall: r(&c.kicks_upcall),
        kicks_here: r(&c.kicks_here),
        over_rate: r(&c.kicks_over_rate),
        nobody_idle: r(&c.kicks_nobody_idle),
        asks: r(&c.asks),
    }
}

impl Counted {
    /// What happened since `before`, for the case's line (reported, not judged).
    fn since(self, before: Self) -> String {
        alloc::format!(
            "pulls {} ({} cache-hot), looks skipped as busy {}, kicks {} at ticks, {} at reschedule upcalls, {} at wake-ups or spawns, not sent: {} over the rate, {} with nobody idle; asks {}",
            self.pulls.wrapping_sub(before.pulls),
            self.pulls_hot.wrapping_sub(before.pulls_hot),
            self.contended.wrapping_sub(before.contended),
            self.kicks_tick.wrapping_sub(before.kicks_tick),
            self.kicks_upcall.wrapping_sub(before.kicks_upcall),
            self.kicks_here.wrapping_sub(before.kicks_here),
            self.over_rate.wrapping_sub(before.over_rate),
            self.nobody_idle.wrapping_sub(before.nobody_idle),
            self.asks.wrapping_sub(before.asks),
        )
    }
}

/// The periodic pull's counts a case reads twice (`pull::PERIODIC`), for what it did in between:
/// reported, not judged.
#[derive(Clone, Copy, Default)]
struct Periodically {
    looked: u64,
    chosen: u64,
    contended: u64,
    pulls: u64,
    across: u64,
    held: u64,
}

impl Periodically {
    fn read() -> Self {
        let p = &pull::PERIODIC;
        let r = |a: &AtomicU64| a.load(Ordering::Relaxed);
        let own = pull::own_sums();
        Self {
            looked: own.looked,
            chosen: r(&p.chosen),
            contended: r(&p.contended),
            pulls: r(&p.pulls),
            across: r(&p.pulls_across_nodes),
            held: own.held,
        }
    }

    /// What happened since `before`, in the order of the counts' own line ([`pull::report`]).
    fn since(self, before: Self) -> Self {
        Self {
            looked: self.looked.wrapping_sub(before.looked),
            chosen: self.chosen.wrapping_sub(before.chosen),
            contended: self.contended.wrapping_sub(before.contended),
            pulls: self.pulls.wrapping_sub(before.pulls),
            across: self.across.wrapping_sub(before.across),
            held: self.held.wrapping_sub(before.held),
        }
    }
}

impl core::fmt::Display for Periodically {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(
            f,
            "the periodic pull meanwhile: busy ticks that looked {}, with a victim worth a look {}, skipped as busy {}, pulls {} ({} leaving a node), ticks held back by an idle processor {}",
            self.looked, self.chosen, self.contended, self.pulls, self.across, self.held
        )
    }
}

fn taking_part(online: &Online) -> Vec<CpuIndex> {
    online
        .cpus()
        .iter()
        .copied()
        .filter(|&cpu| online.takes_part_in_moves(cpu))
        .collect()
}

/// How many of `shared`'s named threads each processor of `cpus` holds, by their locations.
fn held(shared: &Shared, cpus: &[CpuIndex]) -> Vec<usize> {
    cpus.iter()
        .map(|&cpu| {
            shared
                .threads
                .iter()
                .filter(|thread| {
                    thread
                        .name()
                        .is_some_and(|name| sched::queued_on(name, cpu))
                })
                .count()
        })
        .collect()
}

/// Ends a case's threads and waits for them: whether every one that started ended.
fn end(shared: &Shared, tsc_hz: u64) -> bool {
    shared.stop.store(true, Ordering::Release);
    for thread in &shared.threads {
        thread.woken.store(true, Ordering::Release);
        thread.queue.wake_all();
    }
    let done = || shared.ended.load(Ordering::Acquire) == shared.started.load(Ordering::Acquire);
    sched::yield_until(done, tsc_hz, PATIENCE);
    let ended = done();
    set_shared(None);
    ended
}

/// `[a, b, ?]`: each value in order, `?` for none.
fn listed(values: impl Iterator<Item = Option<u64>>) -> String {
    let mut text = String::from("[");
    for (i, value) in values.enumerate() {
        if i > 0 {
            text.push_str(", ");
        }
        match value {
            Some(value) => {
                let _ = write!(text, "{value}");
            }
            None => text.push('?'),
        }
    }
    text.push(']');
    text
}

fn millis(ticks: u64, tsc_hz: u64) -> u64 {
    u64::try_from(u128::from(ticks) * 1000 / u128::from(tsc_hz.max(1))).unwrap_or(u64::MAX)
}

fn after_ms(ticks: Option<u64>, tsc_hz: u64) -> String {
    ticks.map_or_else(
        || alloc::format!("no, in {PATIENCE} s"),
        |t| alloc::format!("yes, after {} ms", millis(t, tsc_hz)),
    )
}

/// How a case ended: judged and held, judged and failed, or not run, which its line says with why
/// (too few processors, no idle processor beside the pair, or capacities that differ) and which the
/// verdict counts as not run, never as a judged pass (the coordinating session's ruling R99-1 on
/// TASKS item 99's review).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Outcome {
    Held,
    Failed,
    NotRun,
}

impl Outcome {
    fn judged(ok: bool) -> Self {
        if ok { Outcome::Held } else { Outcome::Failed }
    }

    /// Whether the proof passes for it: a case not run does not fail it.
    fn passes(self) -> bool {
        self != Outcome::Failed
    }

    /// The case's word in the verdict.
    fn word(self) -> &'static str {
        match self {
            Outcome::Held => "true",
            Outcome::Failed => "false",
            Outcome::NotRun => "not run",
        }
    }
}

/// Each of `cpus`'s capacity now (ADR-0020 S9): S7.3 evens out load scaled by capacity, and the
/// cases count threads, so a case is judged only where the processors it weighs are equal
/// (R99-1; the review's F1). Under QEMU every processor reports the full 1024.
fn capacities(cpus: &[CpuIndex]) -> Vec<u16> {
    cpus.iter()
        .map(|cpu| crate::capacity::current(cpu.get()))
        .collect()
}

fn all_equal(capacities: &[u16]) -> bool {
    capacities.windows(2).all(|pair| pair[0] == pair[1])
}

/// The capacities on a line: "all N" where they are equal, or each one.
fn said(capacities: &[u16]) -> String {
    match capacities.first() {
        Some(&first) if all_equal(capacities) => alloc::format!("all {first}"),
        _ => alloc::format!("{capacities:?}"),
    }
}

/// The hot-only case's thread: yields at once, again and again, so that it and the other two
/// beside it each ran within the cache-hot window at every tick of their processor, and none of
/// them is ever judged cold there.
extern "sysv64" fn yielder(index: u64) -> ! {
    let Some(shared) = shared() else {
        sched::finish(|| {});
    };
    let Some(me) = shared
        .threads
        .get(usize::try_from(index).unwrap_or(usize::MAX))
    else {
        sched::finish(|| {});
    };
    let named = sched::current_thread();
    cpu::without_interrupts(|| *me.name.lock() = named);
    shared.started.fetch_add(1, Ordering::AcqRel);
    let (mut cpu, _) = here_and_now();
    while !shared.stop.load(Ordering::Relaxed) {
        sched::yield_now();
        let (at, _) = here_and_now();
        if at != cpu {
            me.moved.fetch_add(1, Ordering::Relaxed);
            cpu = at;
        }
    }
    sched::finish(move || {
        shared.ended.fetch_add(1, Ordering::AcqRel);
        drop(shared);
    })
}

/// The spread case and each held two: whether every processor that takes part held one of its
/// threads, and how each held two ended ([`Outcome`]).
fn spread(com1: &mut Console, cpus: &[CpuIndex], tsc_hz: u64) -> (bool, Outcome) {
    let Some(&first) = cpus.first() else {
        return (false, Outcome::Failed);
    };
    // Two for each processor, but no more than can wait on the first processor's queue once every
    // other has taken one.
    let wanted = (2 * cpus.len()).min(cpus.len() - 1 + crate::runqueue::CAPACITY - 2);
    let shared = new_shared(wanted, tsc_hz);
    let before = counted();
    let start = rdtsc();
    let mut spawned = 0;
    let mut every = None;
    let budget = tsc_hz.saturating_mul(PATIENCE);
    loop {
        while spawned < wanted && sched::has_room(first) {
            if sched::spawn_balanced(first, hog, u64::try_from(spawned).unwrap_or(u64::MAX))
                .is_err()
            {
                break;
            }
            spawned += 1;
        }
        let lie = held(&shared, cpus);
        let counted_all = lie.iter().sum::<usize>() == spawned;
        let elapsed = rdtsc().wrapping_sub(start);
        if spawned == wanted && counted_all && lie.iter().all(|&n| n >= 1) {
            every = Some(elapsed);
            break;
        }
        if elapsed > budget {
            break;
        }
        sched::yield_now();
        cpu::interrupt_window();
    }
    let lie = held(&shared, cpus);
    // Each held two (TASKS item 99): from when every processor held one, until every processor
    // holds a number of the case's threads within one of their mean, every thread counted, and no
    // two processors other than the boot processor hold more than one apart (the coordinating
    // session's rulings R99-2 on the review and D1 on its delta). Neither counts the boot flow.
    // The boot processor's last case thread is cold only in a short window after every second
    // of its ticks, the boot flow's yields between (R98-1's shape), so whether it gives that thread
    // up is not judged:
    // a condition that needed a look to land in that window would pass or fail by timing. Within
    // one of the mean allows it one case thread above the others, and the others' spread leaves
    // it out; the bound, its boot flow counted, is one above the most another holds, which with
    // N + 2 threads or more is never inside that window (`balance::held_two`). Its count is
    // printed with and without the boot flow, a trend.
    let count = cpus.len();
    let boot = cpus.iter().position(|&cpu| cpu == CpuIndex::BOOT);
    let conditions = |lie: &[usize]| crate::balance::held_two(lie, boot, spawned);
    let on_boot = |lie: &[usize]| boot.and_then(|at| lie.get(at)).copied().unwrap_or(0);
    let capacities_at_start = capacities(cpus);
    let (lowest_wanted, highest_wanted) = (
        spawned.saturating_sub(count).div_ceil(count),
        (spawned + count) / count,
    );
    let periodic_before = Periodically::read();
    let even_start = rdtsc();
    let mut evened = None;
    let mut lie_even = lie.clone();
    while every.is_some() {
        lie_even = held(&shared, cpus);
        let elapsed = rdtsc().wrapping_sub(even_start);
        if conditions(&lie_even).holds() {
            evened = Some(elapsed);
            break;
        }
        if elapsed > budget {
            break;
        }
        sched::yield_now();
        cpu::interrupt_window();
    }
    let periodic_even = Periodically::read().since(periodic_before);
    let capacities_at_end = capacities(cpus);
    let equal = all_equal(&capacities_at_start) && all_equal(&capacities_at_end);
    // Shares over a window on the boot processor's clock.
    let at_start: Vec<u64> = shared
        .threads
        .iter()
        .map(|t| t.ran.load(Ordering::Relaxed))
        .collect();
    let window_start = rdtsc();
    sched::yield_until(|| false, tsc_hz, SHARE_SECONDS);
    let window = rdtsc().wrapping_sub(window_start).max(1);
    let shares: Vec<u64> = shared
        .threads
        .iter()
        .zip(&at_start)
        .map(|(t, &was)| {
            t.ran
                .load(Ordering::Relaxed)
                .wrapping_sub(was)
                .saturating_mul(1000)
                / window
        })
        .collect();
    let lie_after = held(&shared, cpus);
    let moved: u64 = shared
        .threads
        .iter()
        .map(|t| t.moved.load(Ordering::Relaxed))
        .sum();
    let (lowest, highest) = (
        shares.iter().copied().min().unwrap_or(0),
        shares.iter().copied().max().unwrap_or(0),
    );
    let after = counted();
    let ended = end(&shared, tsc_hz);
    drop(shared);
    let ok = spawned == wanted && every.is_some() && ended;
    let _ = writeln!(
        com1,
        "origin-kernel: scheduler: load balancing: spread: {spawned} of {wanted} threads that never yield started on CPU {first}, {} processors taking part; every processor held one, with every thread counted: {}; held by processor then {lie:?}, {SHARE_SECONDS} s after the wait for each to hold two {lie_after:?}; shares of a processor over those {SHARE_SECONDS} s {lowest} to {highest} per mille; the threads saw themselves on another processor {moved} times; {}; ended {ended}{}",
        cpus.len(),
        after_ms(every, tsc_hz),
        after.since(before),
        if ok { "" } else { ": scheduler failed" }
    );
    let even = if !equal {
        Outcome::NotRun
    } else {
        Outcome::judged(ok && evened.is_some())
    };
    let _ = writeln!(
        com1,
        "origin-kernel: scheduler: load balancing: each held two: {spawned} threads on {count} processors, every processor holding {lowest_wanted} to {highest_wanted} of them (within one of their mean) and no two but CPU {} more than one apart, the boot flow counted in neither; capacities {} at its start and {} at its end; reached: {}, from when every processor held one (budget B24's 100 ms, a trend); held by processor then {lie_even:?}, CPU {} holding {} of them, {} with its boot flow, against a bound of {} (one above the most another holds; within {}, close {}, bounded {}); {}{}",
        CpuIndex::BOOT,
        said(&capacities_at_start),
        said(&capacities_at_end),
        if !equal {
            String::from("capacities differ: not judged, as not run")
        } else if every.is_some() {
            after_ms(evened, tsc_hz)
        } else {
            String::from("not judged: not every processor held one")
        },
        CpuIndex::BOOT,
        on_boot(&lie_even),
        on_boot(&lie_even) + 1,
        conditions(&lie_even).others_most + 1,
        conditions(&lie_even).within,
        conditions(&lie_even).close,
        conditions(&lie_even).bounded,
        periodic_even,
        if even.passes() {
            ""
        } else {
            ": scheduler failed"
        }
    );
    (ok, even)
}

/// The two-alone case (TASKS item 148): whether another processor took one of the two, through an
/// ask.
fn two_alone(com1: &mut Console, online: &Online, cpus: &[CpuIndex], tsc_hz: u64) -> Outcome {
    let (Some(&on), true) = (cpus.get(1), cpus.len() >= 3) else {
        let _ = writeln!(
            com1,
            "origin-kernel: scheduler: load balancing: two alone: needs three processors taking part ({}): not run",
            cpus.len()
        );
        return Outcome::NotRun;
    };
    let Ok(on_index) = u32::try_from(on.get()) else {
        let _ = writeln!(
            com1,
            "origin-kernel: scheduler: load balancing: two alone: CPU {on}'s index does not fit 32 bits: not run"
        );
        return Outcome::NotRun;
    };
    // The processors that may take one: those that take part but the boot processor, whose boot
    // flow runs the case, and `on`; of them, those that share `on`'s last-level cache and have a
    // capacity, since one with none makes no pass and so never asks (the review's R148-5).
    let sharing = cpus
        .iter()
        .skip(2)
        .filter(|cpu| pull::reach(cpu.get(), on_index).is_some_and(|(step, _)| step.shares_cache))
        .filter(|cpu| crate::capacity::current(cpu.get()) != 0)
        .count();
    if sharing == 0 {
        let _ = writeln!(
            com1,
            "origin-kernel: scheduler: load balancing: two alone: no processor taking part beside CPU {on} and the boot processor shares its last-level cache: not run (across one, nothing takes the waiting one of two that alternate today, R98-1)"
        );
        return Outcome::NotRun;
    }
    let shared = new_shared(2, tsc_hz);
    let before = counted();
    let spawned = (0..2u64).all(|i| affinity::spawn_balanced_in(on, hog, i, &[on_index]).is_ok());
    // Both have run on that processor, which is all their affinity allows: they alternate at its
    // ticks from here.
    sched::yield_until(
        || shared.started.load(Ordering::Acquire) == 2,
        tsc_hz,
        PATIENCE,
    );
    let started = shared.started.load(Ordering::Acquire) == 2;
    let at_widening = held(&shared, cpus);
    // `held` lists the processors in `cpus`'s order, and `on` is `cpus[1]`.
    let there = at_widening.get(1) == Some(&2) && at_widening.iter().sum::<usize>() == 2;
    let (asked_before, held_back_before) = (asks_taken(on), held_back());
    let in_place = started
        && shared.threads.iter().all(|thread| {
            thread.name().is_some_and(|t| {
                affinity::set_affinity(t, affinity::Wanted::Any, online)
                    == Ok(affinity::Changed::InPlace)
            })
        });
    let start = rdtsc();
    let mut apart = None;
    let budget = tsc_hz.saturating_mul(PATIENCE);
    while in_place && apart.is_none() && rdtsc().wrapping_sub(start) < budget {
        if held(&shared, cpus).iter().filter(|&&n| n >= 1).count() >= 2 {
            apart = Some(rdtsc().wrapping_sub(start));
        }
        sched::yield_now();
        cpu::interrupt_window();
    }
    let lie = held(&shared, cpus);
    let after = counted();
    // The asks CPU `on`'s queue took (the review's R148-1), not the machine's.
    let asks = asks_taken(on).wrapping_sub(asked_before);
    let (over_rate, not_first) = {
        let (rate, first) = held_back();
        (
            rate.wrapping_sub(held_back_before.0),
            first.wrapping_sub(held_back_before.1),
        )
    };
    let ended = end(&shared, tsc_hz);
    drop(shared);
    let ok = spawned && started && there && in_place && apart.is_some() && asks >= 1 && ended;
    let _ = writeln!(
        com1,
        "origin-kernel: scheduler: load balancing: two alone: two threads that never yield, allowed CPU {on} alone until both had started (spawned {spawned}, started {started}, both held there {there}), then any processor, in place {in_place}; another processor took one: {}, through asks to CPU {on} {asks} ({sharing} processors beside it share its last-level cache; across one it would not, R98-1), asks held back meanwhile by the asker's rate {over_rate} and as not the first of the source's tick {not_first}; held by processor {lie:?}; since the spawn: {}; ended {ended}{}",
        after_ms(apart, tsc_hz),
        after.since(before),
        if ok { "" } else { ": scheduler failed" }
    );
    Outcome::judged(ok)
}

/// The asks processor `cpu`'s queue has taken since boot (`RunQueue::asks`), read under its lock.
fn asks_taken(cpu: CpuIndex) -> u64 {
    sched::QUEUES
        .get(cpu.get())
        .map_or(0, |queue| cpu::without_interrupts(|| queue.lock().asks().0))
}

/// The asks held back since boot, on every processor: by the asker's own rate, and as not the
/// first of the source's tick (`pull::Counts`).
fn held_back() -> (u64, u64) {
    let c = &pull::COUNTS;
    (
        c.asks_over_rate.load(Ordering::Relaxed),
        c.asks_not_first.load(Ordering::Relaxed),
    )
}

/// The kick case: whether every wake-up made on the waker's processor sent its kick, and one of
/// their threads ran elsewhere. Every wakee blocks there, so each boot judges all of them (TASKS
/// item 194).
fn kick(com1: &mut Console, online: &Online, cpus: &[CpuIndex], tsc_hz: u64) -> bool {
    let Some(&on) = cpus.first() else {
        return false;
    };
    let Ok(on_index) = u32::try_from(on.get()) else {
        let _ = writeln!(
            com1,
            "origin-kernel: scheduler: load balancing: kick: CPU {on}'s index does not fit 32 bits: scheduler failed"
        );
        return false;
    };
    let shared = new_shared(WAKEES, tsc_hz);
    // Each wakee is allowed the waker's processor alone until it has blocked there, so no idle
    // processor can take one first (TASKS item 194).
    let wakees = (0..WAKEES).all(|i| {
        affinity::spawn_balanced_in(on, wakee, u64::try_from(i).unwrap_or(u64::MAX), &[on_index])
            .is_ok()
    });
    let total = u64::try_from(WAKEES).unwrap_or(u64::MAX);
    sched::yield_until(
        || shared.parked.load(Ordering::Acquire) == total,
        tsc_hz,
        PATIENCE,
    );
    let parked = shared.parked.load(Ordering::Acquire);
    // Every wakee has blocked: each is widened to any processor in place, which sends nothing.
    // `filter` tries every one.
    let widened = if wakees && parked == total {
        shared
            .threads
            .iter()
            .filter(|thread| {
                thread.name().is_some_and(|t| {
                    affinity::set_affinity(t, affinity::Wanted::Any, online)
                        == Ok(affinity::Changed::InPlace)
                })
            })
            .count()
    } else {
        0
    };
    // Counted from here: every wakee has blocked and been widened, so no spawn's kick is in them.
    let before = counted();
    let waking =
        wakees && parked == total && widened == WAKEES && sched::spawn(on, waker, 0).is_ok();
    let ran = || {
        shared
            .threads
            .iter()
            .filter(|t| t.ran_on.load(Ordering::Acquire) != 0)
            .count()
    };
    if waking {
        sched::yield_until(|| ran() == WAKEES, tsc_hz, PATIENCE);
    }
    let after = counted();
    let on_plus = u64::try_from(on.get()).unwrap_or(u64::MAX - 1) + 1;
    let (mut local, mut elsewhere) = (0u64, 0u64);
    let mut latencies: Vec<u64> = Vec::new();
    for thread in &shared.threads {
        let (at, woken, where_, parked_on) = (
            thread.ran_at.load(Ordering::Acquire),
            thread.woken_at.load(Ordering::Acquire),
            thread.ran_on.load(Ordering::Acquire),
            thread.parked_on.load(Ordering::Acquire),
        );
        if parked_on == on_plus {
            local += 1;
            if where_ != 0 && where_ != on_plus {
                elsewhere += 1;
            }
        }
        if where_ != 0 && woken != 0 {
            latencies.push(at.saturating_sub(woken));
        }
    }
    latencies.sort_unstable();
    let (median, largest) = (
        latencies.get(latencies.len() / 2).copied().unwrap_or(0),
        latencies.last().copied().unwrap_or(0),
    );
    // Each wake-up's offset from the waker's processor's last tick, on that processor's own
    // counter (TASKS item 207), judged below; where each wakee ran, judged by nothing.
    let micros = |ticks: u64| {
        u64::try_from(u128::from(ticks) * 1_000_000 / u128::from(tsc_hz.max(1))).unwrap_or(u64::MAX)
    };
    let offsets = listed(shared.threads.iter().map(|t| {
        let offset = t.offset.load(Ordering::Acquire);
        (offset != 0).then(|| micros(offset))
    }));
    let ran_on = listed(
        shared
            .threads
            .iter()
            .map(|t| t.ran_on.load(Ordering::Acquire).checked_sub(1)),
    );
    // Read before the offsets, so that every wake-up whose thread is counted as run has its
    // offset stored (its review's R213-6).
    let all_ran = ran();
    // Each wake-up placed inside the verdict's window, as the waker recorded it, in TSC ticks of
    // its processor (`phase::placed`; TASKS item 213, the coordinating session's ruling Q1): the
    // case's own precondition, which a correct waker cannot fail (ADR-0013 R1 (b)). The period is
    // the verdict's own, from the calibrated rate, not the waker's `tick` (its review's R213-9). A
    // refusal names each offset outside the window and the bound it crossed, in ticks as judged
    // (R213-7).
    let period = tsc_hz / crate::timer::HZ;
    let (from, to) = phase::verdict_window(period);
    let mut outside = String::new();
    for (i, thread) in shared.threads.iter().take(WAKEES).enumerate() {
        let offset = thread.offset.load(Ordering::Acquire);
        let crossed = match phase::placed(offset, period) {
            phase::Placed::Inside => continue,
            phase::Placed::Early if offset == 0 => "with no reading",
            phase::Placed::Early => "before a tenth of a period",
            phase::Placed::Late => "past half a period",
        };
        let gap = if outside.is_empty() { "" } else { ", " };
        let _ = write!(
            outside,
            "{gap}wake-up {i} at {} us ({offset} ticks, the window {from} to {to}), {crossed}",
            micros(offset)
        );
    }
    let placed = outside.is_empty();
    let refused = if placed {
        String::new()
    } else {
        alloc::format!(": outside it {outside}")
    };
    let kicked = after.kicks_here.wrapping_sub(before.kicks_here);
    let ended = end(&shared, tsc_hz);
    // Where each wake-up ended against the same tick (TASKS item 213, the ruling Q2): reported,
    // judged by nothing, since nothing bounds the moment from the waker's reading to its wake-up.
    // Read after `end`, which waits for the waker, so the last wake-up's is stored (its review's
    // R213-2).
    let (mut end_most, mut end_late, mut end_period) = (0u64, 0u64, 0u64);
    for thread in shared.threads.iter().take(WAKEES) {
        if thread.offset.load(Ordering::Acquire) == 0 {
            continue;
        }
        let at_end = thread.end.load(Ordering::Acquire);
        end_most = end_most.max(at_end);
        if phase::placed(at_end, period) == phase::Placed::Late {
            end_late += 1;
        }
        if at_end >= period {
            end_period += 1;
        }
    }
    let end_most = micros(end_most);
    drop(shared);
    // `waking` holds only if every wakee blocked and was widened in place; every one of them must
    // then have blocked on `on`, so every wake-up is judged, at every boot (TASKS item 194).
    let ok = waking
        && all_ran == WAKEES
        && local == total
        && kicked == local
        && elsewhere >= 1
        && placed
        && ended;
    let _ = writeln!(
        com1,
        "origin-kernel: scheduler: load balancing: kick: {WAKEES} threads declared for balancing, allowed CPU {on} alone until all had blocked, blocked beside a thread on CPU {on} that never yields (blocked {parked}, {local} of them on CPU {on}, then widened to any processor in place {widened}, waker started {waking}), woken one at a time: {all_ran} ran; of the {local} wake-ups made on CPU {on}, kicks sent {kicked}, threads that ran on another processor {elsewhere}; from the wake-up to running: median {median} ns, largest {largest} ns; each wake-up's offset from CPU {on}'s last tick, both readings on that processor's own counter, {offsets} us, each inside a tenth to a half of a period {placed}{refused} (TASKS items 207 and 213); at each wake-up's end, from that tick, on the waker's own counter read with no lock: largest {end_most} us, ended past half a period {end_late}, ended a period or more after the recorded tick {end_period}; and the processor each wakee ran on {ran_on} (judged by nothing); {}; ended {ended}{}",
        after.since(before),
        if ok { "" } else { ": scheduler failed" }
    );
    ok
}

/// A case of a pair (the module documentation, "The cases of a pair").
#[derive(Clone, Copy, PartialEq, Eq)]
enum Pair {
    UnevenByTwo,
    Beside,
    UnevenByOne,
    ThreeAndTwo,
    HotOnly,
}

impl Pair {
    /// Its name on its line.
    fn name(self) -> &'static str {
        match self {
            Pair::UnevenByTwo => "uneven by two",
            Pair::Beside => "beside idle processors",
            Pair::UnevenByOne => "uneven by one",
            Pair::ThreeAndTwo => "three and two",
            Pair::HotOnly => "hot only",
        }
    }

    /// The threads it starts on `a`.
    fn on_a(self) -> usize {
        match self {
            Pair::UnevenByTwo | Pair::Beside | Pair::HotOnly | Pair::ThreeAndTwo => 3,
            Pair::UnevenByOne => 2,
        }
    }

    /// The threads it starts on `b`, which never yield.
    fn on_b(self) -> usize {
        match self {
            Pair::ThreeAndTwo => 2,
            _ => 1,
        }
    }

    /// What its threads on `a` run: never yielding, or, for hot only, yielding at once.
    fn on_a_runs(self) -> extern "sysv64" fn(u64) -> ! {
        match self {
            Pair::HotOnly => yielder,
            _ => hog,
        }
    }
}

/// The pair a case runs on (the module documentation, "The cases of a pair"): `a`, the first
/// processor that takes part other than the boot processor, and `b`, the first of the others but
/// the boot processor reached from `a` at the widest level (`widest`, by the level's crossing a node and then its group's
/// size) or at the narrowest. With the step a move from `a` to `b` is made at, and that level's
/// group's size.
fn pair(
    cpus: &[CpuIndex],
    widest: bool,
) -> Option<(CpuIndex, CpuIndex, crate::balance::Step, usize)> {
    // The boot processor by name, as "beside" and each held two name it (the delta review's D9):
    // on QEMU's machines it is also the first that takes part.
    let a = *cpus.iter().find(|&&cpu| cpu != CpuIndex::BOOT)?;
    let from = u32::try_from(a.get()).ok()?;
    let others = cpus
        .iter()
        .copied()
        .filter(|&cpu| cpu != a && cpu != CpuIndex::BOOT);
    let mut best: Option<(CpuIndex, crate::balance::Step, usize)> = None;
    for cpu in others {
        let Some((step, size)) = pull::reach(cpu.get(), from) else {
            continue;
        };
        let key = (step.crosses_node, size);
        let better = best.is_none_or(|(_, was, was_size)| {
            let was_key = (was.crosses_node, was_size);
            if widest { key > was_key } else { key < was_key }
        });
        if better {
            best = Some((cpu, step, size));
        }
    }
    best.map(|(b, step, size)| (a, b, step, size))
}

/// Waits, yielding as the spread case does (the boot context cannot sleep), until `done` holds or
/// [`PATIENCE`] passes: how long it took, in TSC ticks, if it held.
fn wait_until(done: impl Fn() -> bool, tsc_hz: u64) -> Option<u64> {
    let start = rdtsc();
    let budget = tsc_hz.saturating_mul(PATIENCE);
    loop {
        let elapsed = rdtsc().wrapping_sub(start);
        if done() {
            return Some(elapsed);
        }
        if elapsed > budget {
            return None;
        }
        sched::yield_now();
        cpu::interrupt_window();
    }
}

/// Each thread's share of a processor over [`SHARE_SECONDS`], in per mille, on the boot
/// processor's clock.
fn shares_over_a_window(shared: &Shared, tsc_hz: u64) -> Vec<u64> {
    let at_start: Vec<u64> = shared
        .threads
        .iter()
        .map(|t| t.ran.load(Ordering::Relaxed))
        .collect();
    let window_start = rdtsc();
    sched::yield_until(|| false, tsc_hz, SHARE_SECONDS);
    let window = rdtsc().wrapping_sub(window_start).max(1);
    shared
        .threads
        .iter()
        .zip(&at_start)
        .map(|(t, &was)| {
            t.ran
                .load(Ordering::Relaxed)
                .wrapping_sub(was)
                .saturating_mul(1000)
                / window
        })
        .collect()
}

/// A case of a pair: how it ended ([`Outcome`]; the module documentation, "The cases of a
/// pair").
fn pair_case(com1: &mut Console, cpus: &[CpuIndex], tsc_hz: u64, case: Pair) -> Outcome {
    let name = case.name();
    if cpus.len() < 3 {
        let _ = writeln!(
            com1,
            "origin-kernel: scheduler: load balancing: {name}: needs three processors taking part ({}): not run",
            cpus.len()
        );
        return Outcome::NotRun;
    }
    let Some((a, b, step, size)) = pair(cpus, case == Pair::UnevenByTwo) else {
        let _ = writeln!(
            com1,
            "origin-kernel: scheduler: load balancing: {name}: no pair of processors found: scheduler failed"
        );
        return Outcome::Failed;
    };
    let (Ok(a_index), Ok(b_index)) = (u32::try_from(a.get()), u32::try_from(b.get())) else {
        return Outcome::Failed;
    };
    // Beside idle processors: the processors beside the pair that can idle, the boot processor
    // aside, since its boot flow runs the proof and it never makes an idle pass (R99-3; the
    // review's F2). Without one, the case has nothing to show.
    let beside: Vec<CpuIndex> = cpus
        .iter()
        .copied()
        .filter(|&cpu| cpu != a && cpu != b && cpu != CpuIndex::BOOT)
        .collect();
    if case == Pair::Beside && beside.is_empty() {
        let _ = writeln!(
            com1,
            "origin-kernel: scheduler: load balancing: {name}: no idle processor beside the pair (CPU {a} and CPU {b}; the boot processor runs the boot flow): not run"
        );
        return Outcome::NotRun;
    }
    let capacities_at_start = capacities(&[a, b]);
    let set = [a_index.min(b_index), a_index.max(b_index)];
    let (on_a, on_b) = (case.on_a(), case.on_b());
    let shared = new_shared(on_a + on_b, tsc_hz);
    let before = counted();
    let periodic_before = Periodically::read();
    let pair_cpus = [a, b];
    let spawn_on = |cpu: CpuIndex, entry: extern "sysv64" fn(u64) -> !, from: usize, to: usize| {
        (from..to).all(|i| {
            affinity::spawn_balanced_in(cpu, entry, u64::try_from(i).unwrap_or(u64::MAX), &set)
                .is_ok()
        })
    };
    let started_at_least = |n: usize| {
        let n = u64::try_from(n).unwrap_or(u64::MAX);
        wait_until(|| shared.started.load(Ordering::Acquire) >= n, tsc_hz).is_some()
    };
    let spawned = if case == Pair::ThreeAndTwo {
        // `a`'s three first, while `b` is idle: `b`'s idle pull takes one of them, and then two
        // more start on `b`, so that they lie two and three with a cold thread waiting on `b`.
        spawn_on(a, hog, 0, on_a)
            && started_at_least(on_a)
            && wait_until(|| held(&shared, &pair_cpus) == [2, 1], tsc_hz).is_some()
            && spawn_on(b, hog, on_a, on_a + on_b)
    } else {
        // `b`'s thread first, so that `b` is busy before `a` holds one that waits.
        spawn_on(b, hog, 0, on_b)
            && started_at_least(on_b)
            && spawn_on(a, case.on_a_runs(), on_b, on_a + on_b)
    };
    let started = spawned && started_at_least(on_a + on_b);
    let lie_start = held(&shared, &pair_cpus);
    let hot_before = pull::PERIODIC.hot_taken.load(Ordering::Relaxed);
    let moved_before: u64 = shared
        .threads
        .iter()
        .map(|t| t.moved.load(Ordering::Relaxed))
        .sum();
    let (evened, shares) = match case {
        Pair::UnevenByTwo | Pair::Beside => {
            let evened = if started {
                wait_until(|| held(&shared, &pair_cpus) == [2, 2], tsc_hz)
            } else {
                None
            };
            (evened, shares_over_a_window(&shared, tsc_hz))
        }
        // The window is the case's: its conditions are read at its end.
        Pair::UnevenByOne | Pair::ThreeAndTwo | Pair::HotOnly => {
            (None, shares_over_a_window(&shared, tsc_hz))
        }
    };
    let lie_after = held(&shared, &pair_cpus);
    let moved = shared
        .threads
        .iter()
        .map(|t| t.moved.load(Ordering::Relaxed))
        .sum::<u64>()
        .wrapping_sub(moved_before);
    let periodic = Periodically::read().since(periodic_before);
    let hot_taken = pull::PERIODIC
        .hot_taken
        .load(Ordering::Relaxed)
        .wrapping_sub(hot_before);
    let capacities_at_end = capacities(&[a, b]);
    let after = counted();
    let ended = end(&shared, tsc_hz);
    drop(shared);
    let equal = all_equal(&capacities_at_start) && all_equal(&capacities_at_end);
    let (judged, ok) = match case {
        Pair::UnevenByTwo | Pair::Beside => {
            let ok = started && evened.is_some() && periodic.pulls >= 1 && ended;
            (
                alloc::format!(
                    "each held two: {}; held then {lie_start:?}, {SHARE_SECONDS} s after {lie_after:?}",
                    after_ms(evened, tsc_hz)
                ),
                ok,
            )
        }
        // R99-5: every thread here weighs 8, so S7.3's rule on the published word finds no
        // victim worth a look on any busy processor: 16 less 8 is not more than 8. A move, or a
        // look, is the rule's fault, whatever the cold rule would then refuse.
        Pair::UnevenByOne => {
            let ok = started
                && lie_start == [2, 1]
                && lie_after == [2, 1]
                && moved == 0
                && periodic.chosen == 0
                && ended;
            (
                alloc::format!(
                    "over {SHARE_SECONDS} s ({} ticks at {} Hz) the threads saw themselves on another processor {moved} times, and the periodic pull found a victim worth a look {} times (S7.3's rule moves none and looks at none: the difference is one thread's weight); held then {lie_start:?}, at the end {lie_after:?}",
                    SHARE_SECONDS * crate::timer::HZ,
                    crate::timer::HZ,
                    periodic.chosen
                ),
                ok,
            )
        }
        // As uneven by one, with a waiting thread on `b` judged cold at each of its ticks: S7.3's
        // rule alone keeps the difference of one weight as it is, where uneven by one's pair has
        // the cold rule too (R98-1) and its cold bit keeps every look away. The boot processor may
        // look at `a`, and finds only threads outside their affinity: only moves are judged.
        Pair::ThreeAndTwo => {
            let ok = started && lie_start == [2, 3] && lie_after == [2, 3] && moved == 0 && ended;
            (
                alloc::format!(
                    "CPU {b}, idle, took one of the three started on CPU {a}, and then two more started on CPU {b}; over {SHARE_SECONDS} s the threads saw themselves on another processor {moved} times (S7.3's rule moves none: the difference is one thread's weight, and a waiting thread on CPU {b} is cold); held then {lie_start:?}, at the end {lie_after:?}"
                ),
                ok,
            )
        }
        // R99-7: every thread on `a` ran within the window at each of its ticks, so the periodic
        // pull has no thread it may take there; one taken is a fault in its cold rule.
        Pair::HotOnly => {
            let ok = started && hot_taken == 0 && ended;
            (
                alloc::format!(
                    "every thread on CPU {a} yields at once, so none is judged cold there; periodic pulls of a cache-hot thread meanwhile {hot_taken}; held then {lie_start:?}, at the end {lie_after:?}"
                ),
                ok,
            )
        }
    };
    let beside_said = if case == Pair::Beside {
        let across = beside
            .iter()
            .filter(|cpu| {
                pull::reach(cpu.get(), a_index).is_some_and(|(step, _)| !step.shares_cache)
            })
            .count();
        alloc::format!(
            "; {} idle processors beside the pair (the boot processor not counted), which no case thread's affinity allows, {across} of them sharing no last-level cache with it",
            beside.len()
        )
    } else {
        String::new()
    };
    // Its threads must start and end whatever the capacities: only the balancing condition is
    // not judged where they differ (the delta review's D2).
    let outcome = if !(started && ended) {
        Outcome::Failed
    } else if equal {
        Outcome::judged(ok)
    } else {
        Outcome::NotRun
    };
    let _ = writeln!(
        com1,
        "origin-kernel: scheduler: load balancing: {name}: {on_a} threads that {} on CPU {a} and {on_b} that never yield on CPU {b}, each allowed those two alone; capacities {} and {} at its start, {} and {} at its end; a move between them made at a level of {size} processors, {}, {}, every {} ticks{beside_said}; spawned {spawned}, started {started}; {}; shares of a processor over {SHARE_SECONDS} s {shares:?} per mille (a trend); {periodic}; the idle pull meanwhile: {}; ended {ended}{}",
        if case == Pair::HotOnly {
            "yield at once"
        } else {
            "never yield"
        },
        capacities_at_start[0],
        capacities_at_start[1],
        capacities_at_end[0],
        capacities_at_end[1],
        if step.crosses_node {
            "crossing a NUMA node"
        } else {
            "within a NUMA node"
        },
        if step.shares_cache {
            "sharing a last-level cache"
        } else {
            "sharing no last-level cache"
        },
        step.period,
        if equal {
            judged
        } else {
            String::from("capacities differ: not judged, as not run")
        },
        after.since(before),
        if outcome.passes() {
            ""
        } else {
            ": scheduler failed"
        }
    );
    outcome
}

/// The proof, after the migration proofs: `true` if every case's conditions held.
pub(crate) fn prove(com1: &mut Console, online: &Online, tsc_hz: u64) -> bool {
    let cpus = taking_part(online);
    let withdrawn = sched::pinned::withdrawn();
    if cpus.len() < 2 || withdrawn || !pull::is_set_up() {
        let pass = cpus.len() < 2;
        let _ = writeln!(
            com1,
            "origin-kernel: scheduler: load balancing: {} processors take part in moves, moves withdrawn {withdrawn}, balancing set up {}: not run{}",
            cpus.len(),
            pull::is_set_up(),
            if pass { "" } else { ": scheduler failed" }
        );
        return pass;
    }
    let settled = sched::settle(tsc_hz);
    let counts = || {
        (
            crate::memory::stats().map(|(h, f)| (h.bytes_in_use, f)),
            origin_frame::stack::counts().live,
        )
    };
    let before = counts();
    // The migration proofs withhold the periodic pull for their pulled phases and must have given
    // it back (R99-4): every case below needs it.
    let withheld = pull::periodic_withheld();
    let (spread_ok, even) = spread(com1, &cpus, tsc_hz);
    let _ = sched::settle(tsc_hz);
    let alone = two_alone(com1, online, &cpus, tsc_hz);
    let _ = sched::settle(tsc_hz);
    let kick_ok = kick(com1, online, &cpus, tsc_hz);
    let mut pairs = [Outcome::NotRun; 5];
    for (case, outcome) in [
        Pair::UnevenByTwo,
        Pair::Beside,
        Pair::UnevenByOne,
        Pair::ThreeAndTwo,
        Pair::HotOnly,
    ]
    .into_iter()
    .zip(&mut pairs)
    {
        let _ = sched::settle(tsc_hz);
        *outcome = pair_case(com1, &cpus, tsc_hz, case);
    }
    let [by_two, beside, by_one, three_two, hot_only] = pairs;
    let settled_after = sched::settle(tsc_hz);
    sched::yield_until(|| counts() == before, tsc_hz, 2);
    let back = counts() == before;
    // S10: "periodic pulls take threads that are not" cache-hot, at any level.
    let hot_taken = pull::PERIODIC.hot_taken.load(Ordering::Relaxed);
    let ok = spread_ok
        && even.passes()
        && alone.passes()
        && kick_ok
        && pairs.iter().all(|outcome| outcome.passes())
        && hot_taken == 0
        && !withheld
        && back
        && settled.is_ok()
        && settled_after.is_ok();
    let _ = writeln!(
        com1,
        "origin-kernel: scheduler: load balancing: spread {spread_ok}, each held two {}, two alone {}, kick {kick_ok}, uneven by two {}, beside idle processors {}, uneven by one {}, three and two {}, hot only {}; periodic pulls of a cache-hot thread since boot {hot_taken}; the periodic pull withheld at the start {withheld}; heap, frames and stacks back {back}; settled {} and {}{}",
        even.word(),
        alone.word(),
        by_two.word(),
        beside.word(),
        by_one.word(),
        three_two.word(),
        hot_only.word(),
        settled.is_ok(),
        settled_after.is_ok(),
        if ok { "" } else { ": scheduler failed" }
    );
    ok
}
