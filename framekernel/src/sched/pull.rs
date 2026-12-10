//! The idle pull, the idle kick and the ask (ADR-0020 S7.1, S7.2 and S10, and its Amendment 1;
//! TASKS item 98): how a thread reaches a processor that has nothing to run.
//!
//! Balancing in version 1 moves a thread only by a pull: the processor that will run it is the
//! one that moves it (S7). This module is that mover and what tells it to look:
//!
//! - **The idle pull** ([`idle`]). An application processor's idle flow, before it halts,
//!   publishes that it is idle, chooses the nearest processor that has a thread waiting
//!   (`intuence_sync::balance`, over the levels of [`crate::balance::Plan`]), and under both run
//!   queues' locks takes one thread it may take. It then yields to it.
//! - **The idle kick** ([`kick`]). A processor that finds, at one of its own upcalls, that a
//!   thread balancing may take is ready beside what it runs, tells the nearest idle processor
//!   with one reschedule interrupt, at most one in each of its ticks
//!   (`timer::send_balance_ipi`). The idle flow that takes it makes its pass.
//! - **The ask** (Amendment 1), below.
//! - **The periodic pull** ([`periodic`]; S7.3; TASKS item 99), below.
//!
//! Only threads their spawner declared for balancing are taken ([`super::spawn_balanced`]; the
//! coordinating session's ruling Q10 on this item's contract).
//!
//! # What keeps a processor from idling beside a thread it may take
//!
//! Two things, and the first is the one it rests on. **Every idle application processor makes a
//! pass at each of its own ticks**: the timer's interrupt ends its halt, and its idle flow looks
//! again before it halts again. The kick and the ask only shorten the wait to less than a tick.
//! So a kick that is not sent (the rate was spent, the hint was stale) costs at most a tick.
//!
//! A pass looks at up to [`TRIES`] victims. One that gave it nothing, or that it asked, is not
//! looked at again until every other crowded processor has had its turn: each idle flow keeps a
//! mask of them, a bit a processor (`Setup::held`), so no number of processors it can never take
//! from keeps it from one it can (the reviews' R98-2 and D98-1). When every crowded processor is
//! in the mask, the mask is cleared and they are all looked at again, in the same pass if it has
//! looks left; so a processor kicked by one it has just asked reaches it in that pass.
//!
//! A processor's own queue is looked at only beside a victim's, under the two locks of a look. A
//! thread spawned onto an idle processor by another, which sends no interrupt, waits for that
//! processor's next tick, as it did before this item (the review's D98-10).
//!
//! # What a pull takes
//!
//! A thread that is, under its source's lock: declared for balancing; ready and not running; not
//! pinned by count; one whose hard affinity allows the puller (ADR-0020 S11; TASKS item 100, the
//! coordinating session's ruling Q11: the kick does not read the affinity, so a kick may wake a
//! processor that then takes nothing); settled for the level the pull is made at (S10's move rate,
//! `RunQueue::settled`); not cache-hot, unless the puller shares the source's last-level cache
//! (S10, `RunQueue::cold`); and published in the source's table of contexts
//! (`cpu::frame_published`), so that a move is begun only for a frame that can be lent. Both
//! processors take part in moves (N9), the puller's capacity is above 0 (S9's "avoid"), its queue
//! has room (N13) and nothing of its own to run, and moves are not withdrawn (S20). Of those
//! threads, one that is not cache-hot before one that is, then the lowest pass (`balance::pick`).
//!
//! # The ask (ADR-0020 Amendment 1; owner item 355)
//!
//! A thread whose frame is not published cannot be lent. With exactly two threads that never
//! yield on a processor, the waiting one's frame is always its table's leaving record's between
//! two ticks (`Contexts::switch` publishes it and takes it in one call), so no pull would ever
//! take it. So an idle processor that finds a thread it could otherwise take, unpublished, sends
//! its source one reschedule interrupt, the **ask**, and halts. The source's reschedule upcall
//! runs its step as any other (it switches only if a thread was woken since its last choice);
//! then it publishes its leaving frame and kicks the nearest idle processor ([`kick`], as at any
//! of its upcalls), whose idle flow then pulls the published frame. Every step waits on an
//! event, none on a time.
//!
//! Its bounds: a processor sends at most one balancing interrupt a tick, kicks and asks
//! together (`timer::send_balance_ipi`); a processor takes at most one ask in each of its ticks,
//! however many are idle (`RunQueue::take_ask`, a mark an asker sets under the source's queue
//! lock, which it holds already, and the source's next tick ends); and an ask is sent only for a
//! thread that every other check of the pull would take. With moves withdrawn, none is sent.
//!
//! **What it does not reach.** A processor outside the source's last-level cache takes only a
//! thread that is not cache-hot. Where a processor has exactly two runnable contexts of equal
//! stride that alternate at every tick (two balanced threads; one balanced and one pinned; on
//! the boot processor, the boot flow and one balanced thread), the waiting one has always run
//! within the last tick when a tick comes. It is in fact not cache-hot from one window after
//! the tick until the next tick, but only its own processor judges, at its own ticks and
//! upcalls, and at each of its ticks it has just run. A processor beyond the cache reads that
//! judgement and refuses the thread as hot before it would ask (`screen` judges hotness before
//! publication), so it sends no ask that would bring an upcall. Only an upcall made for another
//! reason, such as an ask from within the cache, could judge it cold before the next tick, and
//! nothing bounds when one comes. So that one thread is not taken across caches by any bound (the
//! reviews' R98-1 and D98-5; a limit, recorded with the item; re-derived for TASKS item 203's
//! spread ticks, its review's R203-7).
//!
//! # The periodic pull (ADR-0020 S7.3; TASKS item 99)
//!
//! At a busy processor's tick, before its queue's step, with interrupts off (the timer's trap),
//! and before the queue's lock is taken for the step (the coordinating session's rulings Q2 to Q4
//! on the item's contract). The processor counts its own ticks; at each, its levels whose period
//! divides the count are due (`balance::due`). If any processor is crowded and none holds the
//! pull back (below), it reads its own census under its own lock, and, if it runs something,
//! chooses at the narrowest due level that has one the heaviest crowded processor of its sibling
//! groups whose published word S7.3's rule accepts: a load above its own by more than the
//! lightest waiting thread's weight, scaled by its capacity, or by one and a half times that at
//! a level that crosses a node (`intuence_sync::balance::busiest`, with `Load::lightest`), and that
//! has a waiting thread its processor judged cold (`Load::cold`). A source where no move of its
//! lightest waiting thread could even the two out, or whose waiting threads were all judged
//! cache-hot, is never looked at under the locks (the coordinating session's ruling (c) on the
//! round's stop of 2026-11-28, and R99-2 on the review). One whose waiting threads are all kept
//! out by their affinity or a pin still is (the review's F7, a limit). Then one look under both
//! locks, taken as a pull takes them (one try each, in index order): it takes one thread the idle
//! pull would take, but only one that is not cache-hot, at any level (S10), and only if moving it
//! lowers the larger of the two loads, past one and a half times its weight where the move leaves
//! a NUMA node (`balance::worth_pulling`). It sends no ask. At most one look and one move a tick.
//!
//! So a busy processor evens out with its siblings to within one thread's weight, and no closer:
//! two threads beside one are left as they are, since moving one would only swap which processor
//! is the heavier (S7's note of 2026-11-28; the coordinating session's ruling Q1 on the contract).
//!
//! **The pass-over** (TASKS item 203; S7.3's note on it; the coordinating session's ruling Q1 on
//! its finding). A look that moved nothing, for whatever reason (nothing to take under the locks,
//! a lock held at its one try, a move refused or to be tried later, no room here, moves
//! withdrawn), passes its source over at that level's next look (`balance::PassOver`, one word in
//! this processor's [`Own`]): that look then goes to the busiest other source worth one at the
//! level, or to a wider due level, or to none. A move ends it, and so does that level's next look.
//! It is there for a word that stays wrong for a whole period. A queue whose flow yields publishes
//! nothing at the yield: after a tick whose step picks that flow, with a waiting thread judged
//! cold, the flow's yield runs that thread at once, and the word says "a cold thread waits" until
//! the next tick. Since the ticks are spread, a looker reads a source's word at the same point of
//! its period at every look at a level, and with `busiest`'s fixed tie the same source won every
//! look and gave nothing, while another as heavy beside it was never looked at (TASKS item 203's
//! finding: on the two 8-processor machines under QEMU, "each held two" was not reached). After a
//! look that moved nothing, the next look at that level may so compare with a source that is not
//! the busiest, a departure from S7.3's words that its note names.
//!
//! The word itself stays wrong, and the pass-over bounds what it costs only where one source's
//! word stays wrong: to every other look at its level. A second source whose word stays wrong at a
//! narrower level can still keep a wider level from being looked at, since the pass-over is one
//! word for every level and then alternates with period 2 against that level's even period; and
//! two stale sources at one level alternate, while a third there is never looked at (limits; TASKS
//! item 203's review, R1; TASKS item 208 is to count such looks, and to weigh a word for each
//! level beside republishing at a yield).
//!
//! **What a stale word costs, counted** (TASKS item 208, its first part). Both pulls count, of
//! their looks that took nothing, those the source's word drew though it had gone stale: under
//! the source's lock, under which every publication of it is made, the word as it stands passes
//! the rule that drew the look (S7.3's for the periodic pull, `balance::periodic_stale`, against
//! the puller's load and capacity the choice used; a surplus for the idle pull,
//! `balance::idle_stale`), and the word the queue would publish now does not. A word republished
//! between the choice and the lock is read in its new form, so the count is a lower bound. Each is
//! binned by how the context that ran at the source's last balanced tick has left the processor
//! since (`RunQueue::left_since_mark`): a yield; a block, a sleep or a wake-up's preemption; an
//! exit or a move away; not at all, so that another processor changed the queue without
//! publishing it (`sched::migrate` publishes neither queue); or no mark from the source's last
//! tick to tell by. The mark keeps the low 16 bits of the queue's switches and ticks, so a mark
//! exactly a multiple of 65,536 ticks old reads as made at the last tick: a limit. The periodic
//! pull also counts the pass-overs replaced by a look at another level that moved nothing
//! (`PassOver::replaced_by`, R1's mechanism).
//!
//! Report only: no thread's or processor's choice reads them. Their cost: at a balanced tick's
//! mark, four values it has in hand packed into one word and one store; at a periodic tick with a
//! pass-over set, a compare of levels; and on a look that took nothing only, under the locks the
//! look holds already, the published word's comparison, with the word the queue would publish now
//! computed once for it and for its publication (TASKS item 208's review, R208-6). Nothing on the
//! switch path, though the run queue's balancing state grows by one word, which moves the fields
//! a switch reads by eight bytes (R208-9).
//!
//! **The hold.** S7 has the periodic pull keep the machine fair "where every processor is busy",
//! and that is read as its precondition, refined (S7's note of 2026-11-28; the coordinating
//! session's ruling (b) on the round's stop). An idle processor holds every periodic pull back
//! while its passes find nothing to take for a reason the periodic pull's moves create: a waiting
//! thread refused as cache-hot, across a last-level cache. The periodic pull turns one long queue
//! into many processors of two threads, and the waiting one of two that alternate is never judged
//! cold (R98-1, above), so without the hold a processor beyond the cache could idle for good
//! beside them (the round of 2026-11-28, on the 67-processor machine's second package). An idle
//! processor whose passes find no crowded processor, or only threads its hard affinity or a pin
//! keeps out, does not hold it back: the periodic pull's moves did not make that, and its next
//! pass after a spawn, a wake-up or an affinity change judges again. The hold is one bit a
//! processor (`Masks::held_back`), written by its own pass ([`hold`]), and cleared by its tick
//! once it runs a thread (`Element::settle`); a busy tick reads its words before it takes any
//! lock.
//!
//! The hold is machine-wide and has no expiry (S7's note of 2026-11-28; the review's F5). One idle
//! processor beyond a last-level cache that meets hot threads holds every processor's periodic
//! pull back for as long as that lasts, which on machines of many last-level caches may be most
//! of the time. A processor that stopped running its idle flow and its tick with its bit set
//! would hold it back for good: none does today, and S21's offline path, not built, must clear
//! the bit. The ask that judges (TASKS item 99's candidate (a), for the owner) would end it only
//! where it finds the thread cold. The source judges by its own TSC against its tick's mark, and
//! takes only the first ask of each of its ticks (`RunQueue::take_ask`); an idle processor asks
//! at its own ticks, and each processor's periodic timer keeps, for the whole boot, the phase it
//! was started at. So a pair would be relieved only where the earliest asker's ask reaches the
//! source at least the cache-hot window after its tick, and the pull ends before its next one
//! (TASKS item 148's F4; its review's R148-3), unless one of the ways item 148 lists for the owner
//! is added. Since TASKS item 203 those phases are spread: the processor at place `k` of `n`
//! starts its timer `k`/`n` of a period after it sees `GO` (`sched::TickPhase`), so whether an
//! asker is that late depends on `n` and on the asker's place against the source's. That holds
//! where each timer keeps its period and every processor saw `GO` at once; one held back at
//! `GO` (a virtual processor its host had descheduled), or uneven delivery under QEMU's software
//! processor, shifts its phase, and no line shows that (N10). F4's estimate, which took the phases
//! as independent, is qualified in ADR-0020 S7.3's note on TASKS item 203.
//!
//! A move leaves a NUMA node only by this pull at a level that crosses one, past its larger
//! threshold, or by the idle pull's outward search when no nearer level had a crowded processor
//! with a surplus (S10's NUMA rule, against the node a thread is on; its home node is not stored:
//! S10's note of 2026-11-28). Both kinds are counted.
//!
//! # Locks
//!
//! A pull takes the two run-queue locks in CPU-index order, then the move gate, inside
//! `cpu::move_context`; it takes no other lock, frees nothing and drops no stack, so no TLB
//! shootdown starts under a queue lock (S7, "Locks"). It does not wait for either queue lock:
//! with one try, held, it leaves that victim for this pass, so that many idle processors that
//! look at one crowded one at the same tick do not queue on its lock with interrupts off (the
//! review's R98-7; the coordinating session's ruling of 2026-11-25). A kick is made under its own processor's queue lock
//! alone. The published elements and the hints are atomics.
//!
//! A look made at a tick, the periodic pull's and an idle pass's, would meet a source in its own
//! tick, holding its own lock for the step, if their ticks fell together: and with every timer
//! started at `GO`, on a machine whose timers keep their period, they would for the whole boot,
//! so that one try failed at nearly every tick (TASKS item 203, on a KVM runner). The processors'
//! ticks are spread over the period instead (`sched::TickPhase`), so a look at one processor's
//! tick does not fall in its source's own tick wherever their places lie farther apart than that
//! tick takes. The source's lock is still taken by whatever else takes it: its own yields, blocks,
//! sleeps and upcalls, spawns onto it, moves, wake-ups and other looks. On a machine of many
//! processors adjacent places are a period over their number apart, about 150 us on 65, which a
//! tick under QEMU's software processor can outlast (TASKS item 203's review, R203-5).
//!
//! # Interrupts off
//!
//! Each victim a pass tries is its own interrupts-off section: the search, both queue locks, the
//! checks and at most one move. Interrupts are on between them (the contract's §2; the
//! coordinating session's ruling of 2026-11-25, which found the pass first built as one section).
//! The last section publishes that the processor is idle, reads who is crowded once more, looks
//! at what it found, and ends in the halt (`sti; hlt`), so no interrupt can fall between that
//! read and the halt: one that arrives meanwhile ends the halt at once. A look takes a queue
//! lock with one try and no pause, and leaves a victim whose lock is held ([`LOCK_TRIES`]). An
//! ask is decided and this processor's interrupt claimed inside a section, and sent after it,
//! with interrupts on; the last section then looks at the asked processor once more, so that an
//! answer that came in between is taken. No kick is sent from a pass: kicks are sent by the
//! scheduler's upcalls and by wake-ups, inside their own sections. Each section's time is
//! kept against budget B18, the pass's whole length as a trend ([`Counts::longest_pass`]). The
//! idle flow runs with interrupts on outside its sections, as it did before this item: its reap is
//! preemptible (`run_ap`; the review's D98-2).
//!
//! # What it costs where no thread is declared for balancing
//!
//! - **A switch:** nothing in `with_queue`, `RunQueue::switch` and `follow_thread`, which are
//!   not edited. But the run queue's steps that lead to one pay for the cache-hot rule whether or
//!   not a thread is balanced: **a block, a sleep and a wake-up's preemption** each set one bit
//!   in a word of the queue (`RunQueue::ran`), under the lock they hold already. The static
//!   counts and the IPC ping-pong against the base are this item's evidence for it (the review's
//!   D98-7).
//! - **A spawn and an exit:** a spawn writes the slot's balancing state (six words of the
//!   queue), an exit two.
//! - **A tick:** one test of the queue's `balanced` bits, and [`ticked`], out of line: the
//!   rate's renewal, the idle flag, and this processor's two hint bits, about ten loads, two of
//!   them of the shared hint words. Before them, the periodic pull's tests ([`periodic`]; TASKS
//!   item 99): with balancing set up and this processor taking part, a load and a store of its
//!   own tick count on a line only it writes (`sched::PERIODIC_HERE`); then the crowded hints'
//!   words, and, with someone crowded, the withheld flag, the withdrawal, this processor's idle
//!   flag, its due test and the held-back hints' words, each a load; then its own lock and
//!   census only if all of them let it look.
//! - **A reschedule upcall:** the same test, and [`left_idle`]: one load, and one store when the
//!   processor was idle.
//! - **A wake-up:** in its local branch only, one load of the woken record's declaration.
//! - **An idle pass:** the idle flag's store, a fence, and a read of the crowded hints' words.

use core::sync::atomic::{
    AtomicBool, AtomicU64,
    Ordering::{AcqRel, Acquire, Relaxed, Release},
};

use alloc::boxed::Box;
use alloc::vec::Vec;
use core::fmt::Write;

use intuence_frame::once::SetOnce;
use intuence_frame::sync::balance::{self as published, Element, Hints, Load, Masks, Victim};
use intuence_frame::sync::{SpinGuard, SpinLock};
use intuence_frame::trap::{Here, InterruptsOff, Pinned, Switch};

use super::{ACTIVE, BALANCE, PERIODIC_HERE, Placed, QUEUES, RunQueue, Unmoved, pinned};
use crate::balance::{self, CacheFrom, Candidate, Plan};
use crate::console::Console;
use crate::cpu::{self, CpuIndex, ThisCpu, rdtsc};
use crate::runqueue::{CAPACITY, Census, Left};
use crate::timer;

/// Victims an idle pass looks at under their locks before it halts.
const TRIES: usize = 3;
/// Tries at one queue lock before a look leaves that victim (the module documentation, "Locks"):
/// one, with no pause, so that a look never waits for a busy processor (the coordinating
/// session's ruling of 2026-11-25).
const LOCK_TRIES: u32 = 1;
/// More levels than a processor's plan can have: one for each kind of scheduling domain, and one
/// to spare ([`kick`]'s table of them).
const LEVELS: usize = 8;

/// What balancing is set up with, once, before any thread balancing may take exists.
struct Setup {
    masks: Masks,
    /// Each processor's levels and their periods. Leaked: made once, never freed, as the
    /// per-processor tables are.
    plan: &'static Plan,
    /// For each CPU index, its groups, narrowest first, as `intuence_sync::balance` takes them.
    levels: Vec<Vec<&'static [u32]>>,
    /// For each CPU index, whether it takes part in moves (`smp::Online::takes_part_in_moves`).
    takes_part: Vec<bool>,
    /// For each CPU index, the victims its idle flow passes over for now, a bit a processor (the
    /// module documentation). A row is set, read and cleared by its own processor's idle flow
    /// alone.
    held: Vec<Hints>,
    /// The cache-hot window, in TSC ticks.
    window: u64,
    /// Budget B18's 50 us, in TSC ticks: what [`Counts::over_b18_quiet`] counts passes against.
    b18: u64,
}

impl Setup {
    fn takes_part(&self, cpu: usize) -> bool {
        self.takes_part.get(cpu).copied().unwrap_or(false)
    }
}

static SETUP: SetOnce<Setup> = SetOnce::new();

/// Sets balancing up from the scheduling domains (`domains::DOMAINS`) and says so on one line.
/// The boot flow, once, before the first thread balancing may take is spawned and before any
/// count of the heap is taken: what it allocates is kept for good.
///
/// Without the domains, without the memory for the masks, or without a TSC rate the cache-hot
/// window can be counted in (a rate below 1 MHz, or none measured, would make every waiting thread
/// look cold), nothing is set up: no processor pulls and none kicks, and the line says why. The
/// plan and the lists beside it are allocated as the rest of the boot's tables are: a heap that
/// cannot hold them stops the kernel.
pub(crate) fn set_up(com1: &mut Console, online: &crate::smp::Online, tsc_hz: u64) {
    let made = (|| {
        let domains = crate::domains::DOMAINS
            .get()
            .ok_or("the domains were not built")?;
        if tsc_hz < 1_000_000 {
            return Err("the TSC's rate is not known");
        }
        let count = QUEUES.indexes();
        let masks = Masks::new(count).ok_or("no memory for its masks")?;
        let held = (0..count)
            .map(|_| Hints::new(count))
            .collect::<Option<Vec<_>>>()
            .ok_or("no memory for its masks")?;
        let shapes = balance::shapes(&domains.tree);
        let plan: &'static Plan = Box::leak(Box::new(Plan::build(
            &shapes,
            domains.tree.cpus(),
            count,
            domains.caches_reported,
            domains.node_order.len(),
        )));
        let takes_part: Vec<bool> = (0..count)
            .map(|cpu| CpuIndex::new(cpu).is_some_and(|c| online.takes_part_in_moves(c)))
            .collect();
        Ok::<_, &'static str>(Setup {
            masks,
            plan,
            levels: (0..count).map(|cpu| plan.levels(cpu)).collect(),
            takes_part,
            held,
            window: (tsc_hz / 1_000_000).saturating_mul(balance::HOT_MICROS),
            b18: (tsc_hz / 1_000_000).saturating_mul(50),
        })
    })();
    match made {
        Ok(setup) => {
            let taking = setup.takes_part.iter().filter(|&&t| t).count();
            let cache = match setup.plan.cache_from {
                CacheFrom::Reported => "the processors' reports",
                CacheFrom::Package => "the package, since no processor reports a cache",
                CacheFrom::Nobody => "nothing: no two processors share one",
            };
            let _ = writeln!(
                com1,
                "intuence-kernel: balancing: idle pull and idle kick set up: {taking} of {} processors take part in moves; a cache-hot thread (ran within {} us) stays in its last-level cache, read from {cache}; a thread moves again after more than 1, 4 or 16 ticks, by the widest level its move crosses",
                online.cpus().len(),
                balance::HOT_MICROS,
            );
            let _ = SETUP.set(setup);
        }
        Err(why) => {
            let _ = writeln!(
                com1,
                "intuence-kernel: balancing: not set up ({why}): no processor pulls or kicks"
            );
        }
    }
}

/// What the idle pull, the idle kick and the ask have done since the boot began: counts, each
/// raised with a relaxed add off every hot path, and read for a proof's line.
#[derive(Debug, Default)]
pub(crate) struct Counts {
    /// Threads pulled; how many of them were cache-hot (taken inside their cache); how many
    /// carried a wake-up that had come before they blocked (N1); and how many had arrived on
    /// their source by a move before (a thread moved, and then pulled).
    pub(crate) pulls: AtomicU64,
    pub(crate) pulls_hot: AtomicU64,
    pub(crate) pulls_carrying: AtomicU64,
    pub(crate) pulls_again: AtomicU64,
    /// Idle passes made; those that found no crowded processor to look at; and those that found
    /// a thread of the processor's own ready.
    pub(crate) passes: AtomicU64,
    pub(crate) no_victim: AtomicU64,
    pub(crate) own: AtomicU64,
    /// Looks under a victim's lock that took nothing, and looks given up because a queue lock
    /// was held.
    pub(crate) nothing: AtomicU64,
    pub(crate) contended: AtomicU64,
    /// Of the looks that took nothing, those the source's word drew though it had gone stale
    /// ([`balance::idle_stale`]; TASKS item 208), by how the source changed since its last
    /// balanced tick without publishing ([`RunQueue::left_since_mark`], [`count_stale`]).
    pub(crate) stale: [AtomicU64; 5],
    /// Threads passed over, by reason, each time one was looked at: pinned by count; outside their
    /// hard affinity (TASKS item 100); moved too recently; cache-hot; not published.
    pub(crate) pinned: AtomicU64,
    pub(crate) outside: AtomicU64,
    pub(crate) unsettled: AtomicU64,
    pub(crate) hot: AtomicU64,
    pub(crate) unpublished: AtomicU64,
    /// Moves a pull began that were refused, and passes stopped because moves are withdrawn, the
    /// puller's queue had no room, or the table of contexts was full.
    pub(crate) refused: AtomicU64,
    pub(crate) stopped: AtomicU64,
    /// Kicks sent, by where: the tick, the reschedule upcall, a wake-up or a spawn made here.
    pub(crate) kicks_tick: AtomicU64,
    pub(crate) kicks_upcall: AtomicU64,
    pub(crate) kicks_here: AtomicU64,
    /// Kicks not sent: the processor had sent its one for this tick, or nobody was idle.
    pub(crate) kicks_over_rate: AtomicU64,
    pub(crate) kicks_nobody_idle: AtomicU64,
    /// Asks sent (ADR-0020 Amendment 1), and asks not sent: the source had been asked in its
    /// present tick, or this processor had sent its one balancing interrupt for this tick.
    pub(crate) asks: AtomicU64,
    pub(crate) asks_not_first: AtomicU64,
    pub(crate) asks_over_rate: AtomicU64,
    /// A pull of a thread that was not settled, and of a cache-hot thread by a processor outside
    /// its cache. Each asks the run queue again after the choice, so it is 0 unless the test that
    /// refuses such a thread has been taken out; it does not show that test to be right, which
    /// the run queue's host tests and its randomized model do (the review's R98-10).
    pub(crate) too_soon: AtomicU64,
    pub(crate) hot_across: AtomicU64,
    /// The longest idle pass, in TSC ticks of the processor that made it, from its start to its
    /// halt or its pull, its sections and the gaps between them (a trend); the longest of its
    /// interrupts-off sections that made no move, and of those that made one; the longest move a
    /// section made (`sched::carry`, under both queue locks); and the sections longer than budget
    /// B18's 50 us, without a move and with one, of all sections measured of each kind. So a boot
    /// tells a section's own work from a move's, and both from the host's stalls (the
    /// coordinating session's rulings on the first boots' 1.05 ms pass), and gives the sections'
    /// rate past B18 beside a null section's (its ruling R5 on the diagnostic round).
    pub(crate) longest_pass: AtomicU64,
    pub(crate) longest_quiet: AtomicU64,
    pub(crate) longest_moving: AtomicU64,
    pub(crate) longest_move: AtomicU64,
    pub(crate) over_b18_quiet: AtomicU64,
    pub(crate) over_b18_moving: AtomicU64,
    pub(crate) quiet_sections: AtomicU64,
    pub(crate) moving_sections: AtomicU64,
}

/// The counts ([`Counts`]).
pub(crate) static COUNTS: Counts = Counts {
    pulls: AtomicU64::new(0),
    pulls_hot: AtomicU64::new(0),
    pulls_carrying: AtomicU64::new(0),
    pulls_again: AtomicU64::new(0),
    passes: AtomicU64::new(0),
    no_victim: AtomicU64::new(0),
    own: AtomicU64::new(0),
    nothing: AtomicU64::new(0),
    contended: AtomicU64::new(0),
    stale: [const { AtomicU64::new(0) }; 5],
    pinned: AtomicU64::new(0),
    outside: AtomicU64::new(0),
    unsettled: AtomicU64::new(0),
    hot: AtomicU64::new(0),
    unpublished: AtomicU64::new(0),
    refused: AtomicU64::new(0),
    stopped: AtomicU64::new(0),
    kicks_tick: AtomicU64::new(0),
    kicks_upcall: AtomicU64::new(0),
    kicks_here: AtomicU64::new(0),
    kicks_over_rate: AtomicU64::new(0),
    kicks_nobody_idle: AtomicU64::new(0),
    asks: AtomicU64::new(0),
    asks_not_first: AtomicU64::new(0),
    asks_over_rate: AtomicU64::new(0),
    too_soon: AtomicU64::new(0),
    hot_across: AtomicU64::new(0),
    longest_pass: AtomicU64::new(0),
    longest_quiet: AtomicU64::new(0),
    longest_moving: AtomicU64::new(0),
    longest_move: AtomicU64::new(0),
    over_b18_quiet: AtomicU64::new(0),
    over_b18_moving: AtomicU64::new(0),
    quiet_sections: AtomicU64::new(0),
    moving_sections: AtomicU64::new(0),
};

fn count(counter: &AtomicU64, by: u64) {
    if by != 0 {
        counter.fetch_add(by, Relaxed);
    }
}

/// Counts one look drawn by a stale word (TASKS item 208) in `bins`, by how the source changed
/// since its last balanced tick ([`RunQueue::left_since_mark`]): after a yield; after a block, a
/// sleep or a wake-up's preemption; after an exit or a move away; with the context that ran at
/// the mark not having left, so that another processor changed the queue (a `sched::migrate`
/// away publishes neither queue); and with no mark from the source's last tick to tell by (the
/// review's R208-1 and R208-2, the coordinating session's ruling Q2 on it: five bins).
fn count_stale(bins: &[AtomicU64; 5], left: Left) {
    let bin = match left {
        Left::Yielded => 0,
        Left::Blocked => 1,
        Left::Gone => 2,
        Left::Stayed => 3,
        Left::Unmarked => 4,
    };
    if let Some(counter) = bins.get(bin) {
        count(counter, 1);
    }
}

/// What the periodic pull has done since the boot began (ADR-0020 S7.3; TASKS item 99), kept
/// apart from the idle pull's [`Counts`], whose lines the proofs read as the idle pull's. Each is
/// raised with a relaxed add, and read for a report line ([`report`]).
#[derive(Debug)]
pub(crate) struct Periodic {
    /// Looks: busy ticks that found a victim worth a look under the locks; looks given up because
    /// a queue lock was held; looks that took nothing. The ticks themselves, held back or looking,
    /// are each processor's own ([`Own`]).
    pub(crate) chosen: AtomicU64,
    pub(crate) contended: AtomicU64,
    pub(crate) nothing: AtomicU64,
    /// Of the looks that took nothing, those the source's word drew though it had gone stale
    /// ([`balance::periodic_stale`]; TASKS item 208), binned as [`Counts::stale`] is.
    pub(crate) stale: [AtomicU64; 5],
    /// Threads pulled, and of them those whose move left a NUMA node; the idle pull's moves that
    /// left one (`balance::Step::crosses_node`), counted here so that its own line is unchanged.
    pub(crate) pulls: AtomicU64,
    pub(crate) pulls_across_nodes: AtomicU64,
    pub(crate) idle_across_nodes: AtomicU64,
    /// Threads passed over, by reason: the move would not lower the larger load; pinned by count;
    /// outside their hard affinity; moved too recently; cache-hot; not published.
    pub(crate) even: AtomicU64,
    pub(crate) pinned: AtomicU64,
    pub(crate) outside: AtomicU64,
    pub(crate) unsettled: AtomicU64,
    pub(crate) hot: AtomicU64,
    pub(crate) unpublished: AtomicU64,
    /// Moves a look began that were refused, and looks stopped because moves are withdrawn or the
    /// puller's queue had no room.
    pub(crate) refused: AtomicU64,
    pub(crate) stopped: AtomicU64,
    /// A pull of a cache-hot thread by this path at any level. 0 unless every test that refuses
    /// one has been taken out: the published word's cold bit before the locks ([`Load::cold`]),
    /// and under them [`screen`]'s `cold_only` and `balance::pick`'s `hot_allowed`, each of which
    /// refuses one alone (the review of TASKS item 99, N1). The counts' [`Counts::hot_across`] says
    /// the same of a pull across caches.
    pub(crate) hot_taken: AtomicU64,
}

/// The periodic pull's counts ([`Periodic`]).
pub(crate) static PERIODIC: Periodic = Periodic {
    chosen: AtomicU64::new(0),
    contended: AtomicU64::new(0),
    nothing: AtomicU64::new(0),
    stale: [const { AtomicU64::new(0) }; 5],
    pulls: AtomicU64::new(0),
    pulls_across_nodes: AtomicU64::new(0),
    idle_across_nodes: AtomicU64::new(0),
    even: AtomicU64::new(0),
    pinned: AtomicU64::new(0),
    outside: AtomicU64::new(0),
    unsettled: AtomicU64::new(0),
    hot: AtomicU64::new(0),
    unpublished: AtomicU64::new(0),
    refused: AtomicU64::new(0),
    stopped: AtomicU64::new(0),
    hot_taken: AtomicU64::new(0),
};

/// The periodic pull's own counts on one processor (ADR-0020 S7.3; the coordinating session's
/// ruling R99-6 on TASKS item 99's review, its F6): its tick count, on which S10's periods are
/// counted, and what it did at its ticks, held back or looking, with budget B22's figure. On a
/// line of its own (`sched::PERIODIC_HERE`) that only that processor writes, in its timer's trap,
/// so each count is a plain load and store with no read-modify-write and no line shared with
/// another writer; a report sums them ([`own_sums`]).
#[repr(align(64))]
pub(crate) struct Own {
    /// This processor's ticks since balancing was set up, counted while it takes part in moves.
    tick: AtomicU64,
    /// Its ticks, running a thread with someone crowded and a level due, on which no look was
    /// made because an idle processor held the periodic pull back (`Masks::held_back`; the module
    /// documentation, "The hold").
    held: AtomicU64,
    /// Its ticks that took its own lock for its census and, running a thread, looked for a
    /// victim; and budget B22's work on each (a trend): from just before that lock, the wait for
    /// it included, to the end of the look (the review's F8), in its own TSC ticks, their sum
    /// and the longest.
    looked: AtomicU64,
    work: AtomicU64,
    longest: AtomicU64,
    /// The source its last look moved nothing from, at its level, which that level's next look
    /// passes over ([`balance::PassOver`]'s word; TASKS item 203). Read and written only by this
    /// processor, at its ticks.
    passed: AtomicU64,
    /// Its pass-overs replaced by a look at another level that moved nothing
    /// (`PassOver::replaced_by`; TASKS item 208 and its review's R208-4, for TASKS item 203's
    /// review's R1).
    replaced: AtomicU64,
}

impl Own {
    pub(crate) const fn new() -> Self {
        Self {
            tick: AtomicU64::new(0),
            held: AtomicU64::new(0),
            looked: AtomicU64::new(0),
            work: AtomicU64::new(0),
            longest: AtomicU64::new(0),
            passed: AtomicU64::new(0),
            replaced: AtomicU64::new(0),
        }
    }
}

/// Raises one of this processor's own counts ([`Own`]), which it alone writes.
fn bump(cell: &AtomicU64, by: u64) {
    cell.store(cell.load(Relaxed).wrapping_add(by), Relaxed);
}

/// Every processor's own counts ([`Own`]) summed: ticks, held back, looked, B22's work and
/// longest, and the pass-overs replaced. Report only: each is read with a relaxed load while its
/// processor may raise it.
pub(crate) struct OwnSums {
    pub(crate) ticks: u64,
    pub(crate) held: u64,
    pub(crate) looked: u64,
    pub(crate) work: u64,
    pub(crate) longest: u64,
    pub(crate) replaced: u64,
}

/// The sums of the processors' own counts ([`OwnSums`]); all 0 with balancing not set up.
pub(crate) fn own_sums() -> OwnSums {
    let mut sums = OwnSums {
        ticks: 0,
        held: 0,
        looked: 0,
        work: 0,
        longest: 0,
        replaced: 0,
    };
    for own in (0..PERIODIC_HERE.indexes()).filter_map(|cpu| PERIODIC_HERE.get(cpu)) {
        let of = |cell: &AtomicU64| cell.load(Relaxed);
        sums.ticks = sums.ticks.wrapping_add(of(&own.tick));
        sums.held = sums.held.wrapping_add(of(&own.held));
        sums.looked = sums.looked.wrapping_add(of(&own.looked));
        sums.work = sums.work.wrapping_add(of(&own.work));
        sums.longest = sums.longest.max(of(&own.longest));
        sums.replaced = sums.replaced.wrapping_add(of(&own.replaced));
    }
    sums
}

/// Whether the periodic pull is withheld: set by the migration proofs alone for their pulled
/// phases, and by nothing else ([`withhold_periodic`]). On a cache line of its own, which every
/// busy tick with someone crowded reads and only those proofs write, twice each (the delta
/// review's D7).
#[repr(align(64))]
struct Withheld(AtomicBool);

static WITHHELD: Withheld = Withheld(AtomicBool::new(false));

/// The periodic pull withheld for as long as this lives (the coordinating session's ruling R99-4
/// on TASKS item 99's review, its F3): the migration proofs' pulled phases are built for idle
/// pullers alone (`migration_proof`, "The start processor stays crowded, by construction"), and
/// they are Refuse proofs, so their construction must hold. Made by [`withhold_periodic`], which
/// only `migration_proof` calls, and dropped on every way out of a pulled phase, its failures
/// among them; "load balancing" finds it clear when it starts, and its verdict says so.
///
/// S20's withdrawal cannot serve: it withdraws every move, the idle pull's included, which the
/// pulled phases exist to show, and it is never undone (pinned mode). Narrowing it to the periodic
/// path would be this flag under another name.
pub(crate) struct PeriodicWithheld(());

/// Withholds the periodic pull until the guard is dropped. `None` if it is withheld already: the
/// two pulled phases run one after the other, never one inside the other.
pub(crate) fn withhold_periodic() -> Option<PeriodicWithheld> {
    WITHHELD
        .0
        .compare_exchange(false, true, AcqRel, Relaxed)
        .is_ok()
        .then_some(PeriodicWithheld(()))
}

impl Drop for PeriodicWithheld {
    fn drop(&mut self) {
        WITHHELD.0.store(false, Release);
    }
}

/// Whether the periodic pull is withheld now ([`PeriodicWithheld`]).
pub(crate) fn periodic_withheld() -> bool {
    WITHHELD.0.load(Acquire)
}

/// The bounds, as every processor's run queue counted them against its own ticks
/// (`RunQueue::sent`, `RunQueue::asks`): the balancing interrupts sent in all and the most one
/// processor sent in one of its ticks, then the asks taken in all and the most one processor took
/// in one of its ticks. Each "most" is 1, or 0 with none. Each queue is read under its lock.
pub(crate) fn bounds() -> ((u64, u32), (u64, u32)) {
    (0..QUEUES.indexes())
        .filter_map(|cpu| QUEUES.get(cpu))
        .map(|queue| {
            cpu::without_interrupts(|| {
                let queue = queue.lock();
                (queue.sent(), queue.asks())
            })
        })
        .fold(((0, 0), (0, 0)), |(sent, asks), (s, a)| {
            (
                (sent.0.saturating_add(s.0), sent.1.max(s.1)),
                (asks.0.saturating_add(a.0), asks.1.max(a.1)),
            )
        })
}

/// Whether balancing is set up ([`set_up`]): without it no processor pulls.
pub(crate) fn is_set_up() -> bool {
    SETUP.get().is_some()
}

/// Whether the balancing plan's group `group` holds CPU index `to` (`balance::Plan::groups`): what
/// a hard affinity of a group allows (`crate::affinity::Hard::Group`). False for a group the plan
/// does not have, or with balancing not set up.
pub(crate) fn group_holds(group: u32, to: u32) -> bool {
    SETUP.get().is_some_and(|setup| {
        setup
            .plan
            .groups
            .get(group as usize)
            .is_some_and(|members| members.binary_search(&to).is_ok())
    })
}

/// Processor `cpu`'s groups, narrowest first, and the plan's groups' count, for an affinity
/// change's choice of processor (`crate::affinity::nearest`): no groups with balancing not set up.
pub(super) fn levels_of(cpu: usize) -> &'static [&'static [u32]] {
    SETUP
        .get()
        .and_then(|setup| setup.levels.get(cpu))
        .map_or(&[], Vec::as_slice)
}

/// The index of the plan's narrowest group of processor `cpu` that holds at least two processors
/// and leaves out `without`, if there is one: what a proof names as a group affinity.
pub(crate) fn group_without(cpu: usize, without: u32) -> Option<u32> {
    let setup = SETUP.get()?;
    setup.plan.near.get(cpu)?.iter().find_map(|step| {
        let members = setup.plan.groups.get(step.group)?;
        (members.len() >= 2 && members.binary_search(&without).is_err())
            .then(|| u32::try_from(step.group).ok())
            .flatten()
    })
}

/// The step a move from processor `from` to processor `to` is made at, the narrowest of `to`'s
/// levels whose group holds `from`, with that group's size: what the load-balancing proof's
/// cases of a pair choose their pair by (TASKS item 99). `None` with balancing not set up, or
/// where no level of `to` holds `from`.
pub(crate) fn reach(to: usize, from: u32) -> Option<(balance::Step, usize)> {
    let setup = SETUP.get()?;
    setup.plan.near.get(to)?.iter().find_map(|step| {
        let members = setup.plan.groups.get(step.group)?;
        members
            .binary_search(&from)
            .is_ok()
            .then_some((*step, members.len()))
    })
}

/// A pull's looks drawn by a stale word ([`count_stale`]; TASKS item 208), as a report line writes
/// them.
struct Stale<'a>(&'a [AtomicU64; 5]);

impl core::fmt::Display for Stale<'_> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        let [yielded, blocked, gone, stayed, unmarked] =
            self.0.each_ref().map(|bin| bin.load(Relaxed));
        write!(
            f,
            "of them, the source's word stale under its lock: after a yield {yielded}, after a block, a sleep or a wake-up's preemption {blocked}, after an exit or a move away {gone}, with what ran at its last tick not having left {stayed}, with no mark from its last tick {unmarked}"
        )
    }
}

/// One line of every count since the boot began, report only: what a boot's reader needs to
/// see why pulls were or were not made (the review's D98-6). Written after each pulled phase of
/// the migration proofs. `tsc_hz` turns the longest pass into nanoseconds.
pub(crate) fn report(com1: &mut Console, tsc_hz: u64) {
    let of = |counter: &AtomicU64| counter.load(Relaxed);
    let c = &COUNTS;
    let nanos =
        |counter: &AtomicU64| u128::from(of(counter)) * 1_000_000_000 / u128::from(tsc_hz.max(1));
    let _ = writeln!(
        com1,
        "intuence-kernel: balancing: counts since boot: idle passes {}, {} with no crowded processor to look at, {} with a thread of their own ready; pulls {} ({} cache-hot, {} carrying a pending wake-up, {} of a thread moved before); looks that took nothing {} ({}), skipped as busy (its queue lock held) {}; threads passed over: pinned {}, outside their hard affinity {}, moved too recently {}, cache-hot {}, not published {}; moves refused {}, passes stopped {}; kicks {} at ticks, {} at reschedule upcalls, {} at wake-ups or spawns, not sent: {} over the rate, {} with nobody idle; asks {} sent, not sent: {} with the source asked already, {} over the rate; longest idle pass {} ns; its interrupts-off sections: the longest without a move {} ns, with one {} ns, the move itself {} ns; sections over B18's 50 us: {} of {} without a move, {} of {} with one",
        of(&c.passes),
        of(&c.no_victim),
        of(&c.own),
        of(&c.pulls),
        of(&c.pulls_hot),
        of(&c.pulls_carrying),
        of(&c.pulls_again),
        of(&c.nothing),
        Stale(&c.stale),
        of(&c.contended),
        of(&c.pinned),
        of(&c.outside),
        of(&c.unsettled),
        of(&c.hot),
        of(&c.unpublished),
        of(&c.refused),
        of(&c.stopped),
        of(&c.kicks_tick),
        of(&c.kicks_upcall),
        of(&c.kicks_here),
        of(&c.kicks_over_rate),
        of(&c.kicks_nobody_idle),
        of(&c.asks),
        of(&c.asks_not_first),
        of(&c.asks_over_rate),
        nanos(&c.longest_pass),
        nanos(&c.longest_quiet),
        nanos(&c.longest_moving),
        nanos(&c.longest_move),
        of(&c.over_b18_quiet),
        of(&c.quiet_sections),
        of(&c.over_b18_moving),
        of(&c.moving_sections),
    );
    let p = &PERIODIC;
    let own = own_sums();
    let average = u128::from(own.work) * 1_000_000_000
        / u128::from(tsc_hz.max(1))
        / u128::from(own.looked.max(1));
    let longest = u128::from(own.longest) * 1_000_000_000 / u128::from(tsc_hz.max(1));
    let _ = writeln!(
        com1,
        "intuence-kernel: balancing: periodic pull since boot: ticks {} on the processors taking part, {} of them held back by an idle processor; busy ticks that looked {}, with a victim worth a look {}; pulls {} ({} leaving a node, {} cache-hot); looks that took nothing {} ({}), skipped as busy (a queue lock held) {}, stopped {}; moves refused {}; pass-overs replaced by a look at another level that moved nothing {}; threads passed over: the move would not lower the larger load {}, pinned {}, outside their hard affinity {}, moved too recently {}, cache-hot {}, not published {}; the idle pull's moves that left a node {}; its work on a busy processor's tick (budget B22, a trend; from before its own lock, the wait included): {} ns on average over the {} ticks that looked, the longest {} ns; the periodic pull withheld now: {}",
        own.ticks,
        own.held,
        own.looked,
        of(&p.chosen),
        of(&p.pulls),
        of(&p.pulls_across_nodes),
        of(&p.hot_taken),
        of(&p.nothing),
        Stale(&p.stale),
        of(&p.contended),
        of(&p.stopped),
        of(&p.refused),
        own.replaced,
        of(&p.even),
        of(&p.pinned),
        of(&p.outside),
        of(&p.unsettled),
        of(&p.hot),
        of(&p.unpublished),
        of(&p.idle_across_nodes),
        average,
        own.looked,
        longest,
        periodic_withheld(),
    );
}

/// The census of processor `cpu`'s queue as it is weighed: its counts, and its weights scaled by
/// the processor's capacity as it is now (ADR-0020 S9). The lightest waiting weight is left 0, and
/// the cold bit clear: what a queue publishes is [`published_load`], which reads both from the
/// queue.
fn load_of(cpu: usize, census: &Census) -> Load {
    Load {
        runnable: u8::try_from(census.runnable).unwrap_or(u8::MAX),
        waiting: u8::try_from(census.waiting.count_ones()).unwrap_or(u8::MAX),
        load: balance::scaled(census.weight, crate::capacity::current(cpu)),
        lightest: 0,
        cold: false,
    }
}

/// What processor `cpu`'s queue publishes: [`load_of`] its census, with the lightest weight among
/// its waiting threads and whether one of them was judged cold (`balance::waiting_summary`, with
/// `RunQueue::cold`), which a periodic look reads before any lock (`Load::lightest`,
/// `Load::cold`). Out of the switch's way: a balancing path's census only, a loop over the
/// waiting slots (the review's F10).
fn published_load(cpu: usize, queue: &RunQueue<Placed>, census: &Census) -> Load {
    let (lightest, cold) =
        balance::waiting_summary(census.waiting, queue.cold(), |slot| queue.weight(slot));
    Load {
        lightest: u16::try_from(lightest).unwrap_or(u16::MAX),
        cold,
        ..load_of(cpu, census)
    }
}

/// Writes this processor's hold on the periodic pull (`Masks::held_back`; the module
/// documentation, "The hold") as its idle pass found it: `Some(true)`, held; `Some(false)`,
/// released; `None`, as it was. Its own idle flow only. Each mask's word is written only if the
/// bit changes.
fn hold(setup: &Setup, cpu: usize, found: Option<bool>) {
    match found {
        Some(true) => setup.masks.held_back.set(cpu),
        Some(false) => setup.masks.held_back.clear(cpu),
        None => {}
    }
}

/// Processor `cpu`'s element, for a search.
fn element(cpu: u32) -> Option<&'static Element> {
    BALANCE.get(cpu as usize)
}

/// The idle flow's turn (`run_ap`'s loop): one pass of the idle pull, which halts the processor
/// when it finds nothing to run, or, with a thread to run, a yield to it. `flow` is the idle
/// flow's witness: no thread calls this. The idle flow calls it with interrupts on, and goes on
/// with them on.
pub(super) fn idle(flow: Pinned<'_>) {
    // The idle flow's own witness: it never moves, so its processor's index holds across the
    // pass's sections and the interrupts between them.
    let me = cpu::this_cpu(flow.here());
    let start = rdtsc();
    let mut owed = None;
    let run = match SETUP.get() {
        Some(setup) => pass(me, setup, start, &mut owed),
        None => {
            halt();
            false
        }
    };
    if let Some((trigger, on)) = owed {
        pinned::line(trigger, on, "; the thread stays where it is");
    }
    if run {
        // An arrival is marked woken, and the idle flow gives way to any ready thread.
        super::yield_now();
    }
}

/// The halt with nothing to pull: `sti; hlt; cli` in a stretch with interrupts off, so that an
/// interrupt that came before it ends it at once; interrupts on again after it.
fn halt() {
    cpu::without_interrupts(cpu::idle_disabling);
}

/// Keeps one section's time, `took` TSC ticks, of which `carried` in a move
/// ([`Counts::longest_quiet`]).
fn sectioned(took: u64, carried: u64) {
    let c = &COUNTS;
    let over = SETUP.get().is_some_and(|setup| took > setup.b18);
    if carried == 0 {
        c.longest_quiet.fetch_max(took, Relaxed);
        count(&c.quiet_sections, 1);
        count(&c.over_b18_quiet, u64::from(over));
    } else {
        c.longest_moving.fetch_max(took, Relaxed);
        c.longest_move.fetch_max(carried, Relaxed);
        count(&c.moving_sections, 1);
        count(&c.over_b18_moving, u64::from(over));
    }
}

/// What one section of a pass came to.
enum Step {
    /// No crowded processor this flow may look at.
    None,
    /// A look at a victim, and what it came to.
    Looked(u32, Pull),
}

/// One pass of the idle pull on this processor: `true` if the idle flow is to run a thread. It
/// halts the processor itself when there is none, unless a pinned-mode line is owed.
///
/// **Its sections** (the contract's §2; the coordinating session's ruling of 2026-11-25). Each
/// victim tried is its own interrupts-off section: the search, both queue locks, the checks and
/// at most one move. Interrupts are on between them, so a pass holds them off for one look at a
/// time, which is what budget B18 bounds. The last step is one more short section: this
/// processor publishes that it is idle, reads who is crowded once more
/// (`intuence_sync::balance::idle_then_choose`, "Neither misses the other"), looks at what that
/// read found, if anything, and halts in the same stretch, so no interrupt falls between that
/// read and the halt. The pass's whole length, sections and gaps, is kept as a trend
/// ([`Counts::longest_pass`]).
fn pass(
    me: ThisCpu<'_>,
    setup: &Setup,
    start: u64,
    owed: &mut Option<(pinned::Trigger, CpuIndex)>,
) -> bool {
    let index = me.index().get();
    let (Some(own), Some(levels), Some(held), Ok(mine)) = (
        BALANCE.this(me),
        setup.levels.get(index),
        setup.held.get(index),
        u32::try_from(index),
    ) else {
        halt();
        return false;
    };
    // A processor that takes no part in moves, or that is to be avoided (capacity 0, ADR-0020
    // S9), never says it is idle: nobody kicks it, and it pulls nothing.
    if levels.is_empty()
        || !setup.takes_part(index)
        || crate::capacity::current(index) == 0
        || pinned::withdrawn()
    {
        hold(setup, index, Some(false));
        halt();
        return false;
    }
    count(&COUNTS.passes, 1);
    let mut tried = [u32::MAX; TRIES];
    let (mut looked, mut cleared) = (0, false);
    // What this pass's looks found for the hold ([`hold`]).
    let mut found = None;
    // The processor this pass asked, if it asked one: the last section looks at it again.
    let mut asked: Option<u32> = None;
    // A look at the victim `choose` finds, in a section of its own.
    let look = |tried: &[u32; TRIES],
                owed: &mut Option<(pinned::Trigger, CpuIndex)>,
                found: &mut Option<bool>| {
        cpu::without_interrupts_off(|off| {
            let began = rdtsc();
            let allowed = |cpu: u32, _: usize| {
                setup.takes_part(cpu as usize) && !tried.contains(&cpu) && !held.test(cpu as usize)
            };
            let Some(victim) =
                published::choose(mine, &setup.masks.crowded, levels, element, allowed)
            else {
                return Step::None;
            };
            let mut carried = 0;
            let pulled = pull_from(off, me, victim, setup, owed, &mut carried, found);
            sectioned(rdtsc().saturating_sub(began), carried);
            Step::Looked(victim.cpu, pulled)
        })
    };
    while looked < TRIES {
        let (cpu, pulled) = match look(&tried, owed, &mut found) {
            Step::Looked(cpu, pulled) => (cpu, pulled),
            Step::None => {
                // Every crowded processor left is one this flow passes over: they all get
                // another turn, once in a pass, and in this pass if it has looks left.
                if !cleared && held.any() {
                    held.clear_all();
                    cleared = true;
                    continue;
                }
                count(&COUNTS.no_victim, u64::from(looked == 0));
                // No crowded processor at all: nothing here for the periodic pull to have made.
                if looked == 0 {
                    found.get_or_insert(false);
                }
                break;
            }
        };
        if let Some(slot) = tried.get_mut(looked) {
            *slot = cpu;
        }
        looked += 1;
        match settle_look(cpu, pulled, own, held) {
            // Running a thread, or halting with moves withdrawn or no room: no hold either way.
            Then::Run => {
                hold(setup, index, Some(false));
                return finish(start, true, owed);
            }
            Then::Halt => {
                hold(setup, index, Some(false));
                return finish(start, false, owed);
            }
            Then::Next => {}
            Then::Ask(cpu, apic_id) => {
                // The section has ended: the ask goes out with interrupts on, and this processor
                // then idles (ADR-0020 Amendment 1, step 1), by way of the last section.
                timer::send_reschedule_ipi(me, apic_id);
                asked = Some(cpu);
                break;
            }
        }
    }
    // The last section, twice at most: a second only after the first asked a processor, whose
    // answer the second then looks for.
    for _ in 0..2 {
        match last(me, setup, start, &tried, asked, owed, &mut found) {
            Last::Run => return true,
            Last::Idled => return false,
            Last::Ask(cpu, apic_id) => {
                timer::send_reschedule_ipi(me, apic_id);
                asked = Some(cpu);
            }
        }
    }
    // Two asks in one pass: no halt this time; the idle flow's next pass halts.
    false
}

/// What a look at a victim means for the pass.
enum Then {
    /// Run a thread: one was pulled, or one of this processor's own is ready.
    Run,
    /// End the pass and halt: moves are withdrawn, or this queue has no room.
    Halt,
    /// Look at the next victim.
    Next,
    /// Ask processor `.0` to publish, by a reschedule interrupt to APIC ID `.1` that the caller
    /// sends once its section has ended; this processor's balancing interrupt is claimed already.
    Ask(u32, u32),
}

/// What a look at victim `cpu` that came to `pulled` means for the pass.
fn settle_look(cpu: u32, pulled: Pull, own: &Element, held: &Hints) -> Then {
    match pulled {
        Pull::Made => {
            own.leave_idle();
            held.clear_all();
            Then::Run
        }
        Pull::Own => {
            count(&COUNTS.own, 1);
            own.leave_idle();
            Then::Run
        }
        Pull::Stop => {
            count(&COUNTS.stopped, 1);
            Then::Halt
        }
        // The source is asked to publish: this processor idles, and the source's kick wakes it
        // (ADR-0020 Amendment 1, step 1: "it then idles"). The source is passed over in later
        // passes until the others have had their turn, so that a processor whose asks another
        // always answers first still reaches the rest (the review's D98-1).
        Pull::Asked(apic_id) => {
            held.set(cpu as usize);
            Then::Ask(cpu, apic_id)
        }
        Pull::Nothing => {
            count(&COUNTS.nothing, 1);
            held.set(cpu as usize);
            Then::Next
        }
        Pull::Later => Then::Next,
    }
}

/// What the last section came to.
enum Last {
    /// A thread to run.
    Run,
    /// The processor halted and has woken, or a pinned-mode line is owed and it did not halt.
    Idled,
    /// A processor to ask, after the section: it did not halt.
    Ask(u32, u32),
}

/// The pass's last section (the module documentation, "Interrupts off"): this processor
/// publishes that it is idle, reads who is crowded once more, looks at what that read found, and
/// halts, in one stretch with interrupts off. Besides those `tried` does not hold and this flow
/// does not pass over, the read may find `asked`, the processor this pass has just asked: its
/// answer may have come already, and the look then takes the thread it published.
fn last(
    me: ThisCpu<'_>,
    setup: &Setup,
    start: u64,
    tried: &[u32; TRIES],
    asked: Option<u32>,
    owed: &mut Option<(pinned::Trigger, CpuIndex)>,
    holding: &mut Option<bool>,
) -> Last {
    let index = me.index().get();
    let (Some(own), Some(levels), Some(held), Ok(mine)) = (
        BALANCE.this(me),
        setup.levels.get(index),
        setup.held.get(index),
        u32::try_from(index),
    ) else {
        halt();
        return Last::Idled;
    };
    cpu::without_interrupts(|| {
        let then = cpu::without_interrupts_off(|off| {
            let began = rdtsc();
            let allowed = |cpu: u32, _: usize| {
                setup.takes_part(cpu as usize)
                    && (asked == Some(cpu) || (!tried.contains(&cpu) && !held.test(cpu as usize)))
            };
            let found =
                published::idle_then_choose(mine, own, &setup.masks, levels, element, allowed);
            let mut carried = 0;
            let then = found.map(|victim| {
                let pulled = pull_from(off, me, victim, setup, owed, &mut carried, holding);
                settle_look(victim.cpu, pulled, own, held)
            });
            sectioned(rdtsc().saturating_sub(began), carried);
            then
        });
        COUNTS
            .longest_pass
            .fetch_max(rdtsc().saturating_sub(start), Relaxed);
        // The hold, written before the halt so that it stands while this processor idles.
        match then {
            Some(Then::Run | Then::Halt) => hold(setup, index, Some(false)),
            _ => hold(setup, index, *holding),
        }
        match then {
            Some(Then::Run) => Last::Run,
            Some(Then::Ask(cpu, apic_id)) => Last::Ask(cpu, apic_id),
            _ => {
                if owed.is_none() {
                    // With interrupts still off: one that came since the read ends the halt at
                    // once.
                    cpu::idle_disabling();
                }
                Last::Idled
            }
        }
    })
}

/// Ends a pass before its last section: keeps its length and, unless it is to run a thread or a
/// pinned-mode line is owed, halts.
fn finish(start: u64, run: bool, owed: &Option<(pinned::Trigger, CpuIndex)>) -> bool {
    COUNTS
        .longest_pass
        .fetch_max(rdtsc().saturating_sub(start), Relaxed);
    if !run && owed.is_none() {
        halt();
    }
    run
}

/// What one look at a victim came to.
enum Pull {
    /// A thread was pulled.
    Made,
    /// Nothing there for this processor: the next victim, and this one after the others
    /// (`Setup::held`).
    Nothing,
    /// Not now: a queue lock was held at the look's one try, or an ask was held back by
    /// one of its bounds. The next victim, and this one again at the next pass.
    Later,
    /// A thread of this processor's own became ready meanwhile: it runs that.
    Own,
    /// This pass is over: moves are withdrawn, this queue has no room, or a move was refused.
    Stop,
    /// A thread this processor could otherwise take is not published, and its source is to be
    /// asked to publish it (ADR-0020 Amendment 1): this processor's balancing interrupt is
    /// claimed, and the caller sends it to the APIC ID here once its section has ended.
    Asked(u32),
}

/// Takes `lock` within [`LOCK_TRIES`] tries (`intuence_sync::balance::take_within`); counts a look
/// given up if not.
fn take<T>(lock: &SpinLock<T>) -> Option<SpinGuard<'_, T>> {
    let guard = published::take_within(lock, LOCK_TRIES);
    if guard.is_none() {
        count(&COUNTS.contended, 1);
    }
    guard
}

/// Pulls one thread from `victim` to this processor, if it holds one this processor may take.
/// What a look that takes nothing finds for the periodic pull's hold goes into `holding`
/// ([`hold`]).
fn pull_from(
    off: InterruptsOff<'_>,
    me: ThisCpu<'_>,
    victim: Victim,
    setup: &Setup,
    owed: &mut Option<(pinned::Trigger, CpuIndex)>,
    carried: &mut u64,
    holding: &mut Option<bool>,
) -> Pull {
    let to = me.index();
    let (Some(from), Some(step)) = (
        CpuIndex::new(victim.cpu as usize),
        setup.plan.step(to.get(), victim.level),
    ) else {
        return Pull::Nothing;
    };
    let (Some(source_queue), Some(destination_queue)) =
        (QUEUES.get(from.get()), QUEUES.get(to.get()))
    else {
        return Pull::Nothing;
    };
    if from == to {
        return Pull::Nothing;
    }
    // Both queue locks, in index order (`intuence_sync::threads`, "Locks"), as `migrate` takes
    // them, but without a long wait for either.
    let (mut source_guard, mut destination_guard) = if from.get() < to.get() {
        let Some(source) = take(source_queue) else {
            return Pull::Later;
        };
        let Some(destination) = take(destination_queue) else {
            return Pull::Later;
        };
        (source, destination)
    } else {
        let Some(destination) = take(destination_queue) else {
            return Pull::Later;
        };
        let Some(source) = take(source_queue) else {
            return Pull::Later;
        };
        (source, destination)
    };
    let (source, destination) = (&mut *source_guard, &mut *destination_guard);
    // Under the source's lock (S20).
    if pinned::withdrawn() {
        return Pull::Stop;
    }
    // A thread of this processor's own became ready meanwhile.
    if destination.census().runnable != 0 {
        return Pull::Own;
    }
    // Its queue is full of threads that are not ready (N13).
    if !destination.has_room() {
        return Pull::Stop;
    }
    let census = source.census();
    let (waiting, cold) = (census.waiting, source.cold());
    let (mut pinned_by_count, mut outside, mut unsettled, mut hot, mut unpublished) =
        (0, 0, 0, 0, 0);
    let candidates = (1..CAPACITY)
        .filter(|&slot| waiting & (1 << slot) != 0)
        .filter_map(
            |slot| match screen(source, slot, (from, to), &step, cold, false) {
                Ok(candidate) => Some(candidate),
                Err(Some(Passed::Pinned)) => {
                    pinned_by_count += 1;
                    None
                }
                Err(Some(Passed::Outside)) => {
                    outside += 1;
                    None
                }
                Err(Some(Passed::Unsettled)) => {
                    unsettled += 1;
                    None
                }
                Err(Some(Passed::Hot)) => {
                    hot += 1;
                    None
                }
                Err(Some(Passed::Unpublished)) => {
                    unpublished += 1;
                    None
                }
                Err(None) => None,
            },
        );
    let picked = balance::pick(candidates, step.shares_cache);
    count(&COUNTS.pinned, pinned_by_count);
    count(&COUNTS.outside, outside);
    count(&COUNTS.unsettled, unsettled);
    count(&COUNTS.hot, hot);
    count(&COUNTS.unpublished, unpublished);
    let chosen = picked.and_then(|candidate| {
        let placed = source.record(candidate.slot)?;
        Some((candidate, placed, source.frame(candidate.slot)?))
    });
    let Some((candidate, placed, frame)) = chosen else {
        // What the victim's queue holds now, so that a word gone stale stops naming it.
        let now = published_load(from.get(), source, &census);
        // Whether the word had gone stale (TASKS item 208), as `periodic_look` asks, read before
        // the publication below replaces it; counted where the look ends as nothing.
        let stale = element(victim.cpu)
            .is_some_and(|word| balance::idle_stale(word.load(), now))
            .then(|| source.left_since_mark());
        publish_as(from.get(), now, setup);
        // The hold (the module documentation, "The hold"): a thread refused as cache-hot holds
        // the periodic pull back; one that found nothing but threads pins or the hard affinity
        // keep out releases it, unless an earlier look of this pass held it. One moved too
        // recently, or not published (the ask's), changes nothing.
        if hot != 0 {
            *holding = Some(true);
        } else if unsettled == 0 && unpublished == 0 {
            holding.get_or_insert(false);
        }
        if unpublished == 0 {
            if let Some(left) = stale {
                count_stale(&COUNTS.stale, left);
            }
            return Pull::Nothing;
        }
        // The ask (ADR-0020 Amendment 1): a thread passed every other check and is not
        // published. This processor's own rate first, so that the source is not marked as asked
        // by a processor that then cannot send; then the source's mark, under its lock.
        let Some(apic_id) = from.apic_id() else {
            if let Some(left) = stale {
                count_stale(&COUNTS.stale, left);
            }
            return Pull::Nothing;
        };
        if timer::balance_spent(me) {
            count(&COUNTS.asks_over_rate, 1);
            return Pull::Later;
        }
        if !source.take_ask() {
            count(&COUNTS.asks_not_first, 1);
            return Pull::Later;
        }
        // This processor's interrupt is claimed with the source's mark, in the same section, so a
        // source is never marked by a processor that then cannot send. The send itself is the
        // caller's, after the section ends.
        if !timer::claim_balance_ipi(me) {
            return Pull::Later;
        }
        source.note_ask();
        destination.note_sent();
        count(&COUNTS.asks, 1);
        return Pull::Asked(apic_id);
    };
    // Counted apart from the tests above ([`Counts::too_soon`]).
    if !source.settled(candidate.slot, step.period) {
        count(&COUNTS.too_soon, 1);
    }
    if !candidate.cold && !step.shares_cache {
        count(&COUNTS.hot_across, 1);
    }
    let again = source.since_arrival(candidate.slot).is_some();
    let began = rdtsc();
    let moved = super::carry(
        off,
        placed.record(),
        candidate.slot,
        frame,
        (from, &mut *source),
        (to, &mut *destination),
    );
    *carried = carried.saturating_add(rdtsc().saturating_sub(began));
    publish(from.get(), source, setup);
    publish(to.get(), destination, setup);
    drop((source_guard, destination_guard));
    let on = to;
    match super::moved_or_why(moved, |trigger| {
        if pinned::enter(trigger) {
            *owed = Some((trigger, on));
        }
    }) {
        Ok(carried_wake) => {
            count(&COUNTS.pulls, 1);
            count(&COUNTS.pulls_hot, u64::from(!candidate.cold));
            count(&PERIODIC.idle_across_nodes, u64::from(step.crosses_node));
            count(&COUNTS.pulls_carrying, u64::from(carried_wake));
            count(&COUNTS.pulls_again, u64::from(again));
            Pull::Made
        }
        // The frame was published under the source's lock (`Contexts::published` reads the
        // leaving record first, as `lend` does), so `lend` answers this only where the source
        // is between the two stores of a later publication; taken as nothing.
        Err(Unmoved::TryLater) => Pull::Nothing,
        Err(_) => {
            count(&COUNTS.refused, 1);
            Pull::Stop
        }
    }
}

/// Why a pull passed a thread over ([`screen`]): the counts' reasons, in their order.
#[derive(Clone, Copy)]
enum Passed {
    Pinned,
    Outside,
    Unsettled,
    Hot,
    Unpublished,
}

/// Whether a pull made at `step` from processor `from`'s queue `source` to processor `to` may
/// take the thread in `slot`, a thread balancing may take that waits there (the module
/// documentation, "What a pull takes"), with the source's lock held: not pinned by count; one its
/// hard affinity lets run on `to` (`super::affinity`, "Who reads and writes it"); settled for the
/// level's period (S10's move rate); not cache-hot (`cold`, the source's judgement), unless the
/// level shares the source's last-level cache and the pull is not a periodic one (`cold_only`:
/// S10, "periodic pulls take threads that are not"); and published in the source's table of
/// contexts. `Err(None)`: the slot names no record or no frame, passed over uncounted.
fn screen(
    source: &RunQueue<Placed>,
    slot: usize,
    (from, to): (CpuIndex, CpuIndex),
    step: &balance::Step,
    cold: u16,
    cold_only: bool,
) -> Result<Candidate, Option<Passed>> {
    let placed = source.record(slot).ok_or(None)?;
    if placed.record().pins() != 0 {
        return Err(Some(Passed::Pinned));
    }
    if !super::affinity::allows(placed.record(), to) {
        return Err(Some(Passed::Outside));
    }
    if !source.settled(slot, step.period) {
        return Err(Some(Passed::Unsettled));
    }
    let is_cold = cold & (1 << slot) != 0;
    if !is_cold && (cold_only || !step.shares_cache) {
        return Err(Some(Passed::Hot));
    }
    if !cpu::frame_published(from, source.frame(slot).ok_or(None)?) {
        return Err(Some(Passed::Unpublished));
    }
    Ok(Candidate {
        slot,
        pass: source.pass_of(slot),
        cold: is_cold,
    })
}

/// The periodic pull's turn at this processor's tick (ADR-0020 S7.3; the module documentation,
/// "The periodic pull"): called by `sched::on_tick` before its step takes this processor's queue
/// lock, inside the timer's trap, so with interrupts off throughout. At most one look and one move.
///
/// Most ticks end at the first tests, none of which takes a lock or writes a shared line:
/// balancing not set up, this processor taking no part in moves, no processor crowded, the pull
/// withheld for a migration proof's pulled phase ([`PeriodicWithheld`]), moves withdrawn, this
/// processor idle (its tick is its idle pass, S7.1), an idle processor holding the pull back (the
/// module documentation, "The hold"), no level due, its capacity 0, or its queue not active. Its
/// counts are its own ([`Own`]). Then one lock of its own queue for its census, and a processor
/// running nothing stops there. Its work from just before that lock is kept against budget B22.
pub(super) fn periodic(switch: &Switch) {
    let Some(setup) = SETUP.get() else {
        return;
    };
    let me = cpu::this_cpu(switch.here());
    let index = me.index().get();
    let (Some(here), Some(levels), Ok(mine)) = (
        PERIODIC_HERE.this(me),
        setup.levels.get(index),
        u32::try_from(index),
    ) else {
        return;
    };
    if levels.is_empty() || !setup.takes_part(index) {
        return;
    }
    // Only this processor writes its count (the review's N2: counted while it takes part).
    let now = here.tick.load(Relaxed).wrapping_add(1);
    here.tick.store(now, Relaxed);
    if !setup.masks.crowded.any() || periodic_withheld() || pinned::withdrawn() {
        return;
    }
    if BALANCE.this(me).is_none_or(Element::is_idle) {
        return;
    }
    let due = |level: usize| {
        setup
            .plan
            .step(index, level)
            .is_some_and(|step| balance::due(now, step.period))
    };
    // S10's periods divide each other, so with the narrowest level not due none is (the review's
    // F6 (c)).
    if !due(0) {
        return;
    }
    // The hold (the module documentation, "The hold"): an idle processor that finds only threads
    // refused as cache-hot keeps every periodic pull back. Counted on the ticks that would have
    // looked (the delta review's D6).
    if setup.masks.held_back.any() {
        bump(&here.held, 1);
        return;
    }
    let capacity = crate::capacity::current(index);
    let active = ACTIVE.this(me).is_some_and(|active| active.load(Acquire));
    let (Some(queue), true, true) = (QUEUES.this(me), active, capacity != 0) else {
        return;
    };
    let began = rdtsc();
    let own = {
        let queue = queue.lock();
        if !queue.busy() {
            return;
        }
        load_of(index, &queue.census())
    };
    bump(&here.looked, 1);
    // S7.3's rule on the published word, with its lightest waiting thread and its cold bit: the
    // rule `periodic_look` applies again under the locks with the thread it would take.
    let worth = |load: Load, level: usize| {
        setup
            .plan
            .step(index, level)
            .is_some_and(|step| balance::worth_a_look(own.load, load, capacity, step.crosses_node))
    };
    // The pass-over (TASKS item 203; ADR-0020 S7.3's note): the source this processor's last look
    // moved nothing from is passed over at that level's next look, so a word that stays wrong for
    // a whole period does not win every look at a fixed phase.
    let passed = balance::PassOver::from_word(here.passed.load(Relaxed));
    let victim = published::busiest(
        mine,
        &setup.masks.crowded,
        levels,
        due,
        element,
        |cpu, level| setup.takes_part(cpu as usize) && !passed.refuses(cpu, level),
        worth,
    );
    let mut owed = None;
    let look = victim.map(|victim| {
        count(&PERIODIC.chosen, 1);
        let drawn = (own.load, capacity);
        let moved = periodic_look(switch.interrupts_off(), me, victim, setup, &mut owed, drawn);
        (victim.cpu, victim.level, moved)
    });
    if passed.replaced_by(look) {
        bump(&here.replaced, 1);
    }
    let next = passed.after(due, look);
    here.passed.store(next.word(), Relaxed);
    let work = rdtsc().saturating_sub(began);
    bump(&here.work, work);
    if work > here.longest.load(Relaxed) {
        here.longest.store(work, Relaxed);
    }
    if let Some((trigger, on)) = owed {
        pinned::line(trigger, on, "; the thread stays where it is");
    }
}

/// One look of the periodic pull at `victim`, found at the level `victim.level` of this
/// processor's plan: both queue locks, one try each, in index order, as [`pull_from`] takes them;
/// then the thread [`screen`] passes with `cold_only`, of those whose move lowers the larger of
/// the two loads (`balance::worth_pulling`, with both loads from the censuses under the locks and
/// the thread's weight scaled by this processor's capacity), the lowest pass first; and its move.
/// A pinned-mode line owed by a refused move is left in `owed` for the caller, which writes it
/// once the locks are dropped. `true` if a thread moved: a look that moved nothing passes its
/// source over at that level's next look ([`balance::PassOver`]).
fn periodic_look(
    off: InterruptsOff<'_>,
    me: ThisCpu<'_>,
    victim: Victim,
    setup: &Setup,
    owed: &mut Option<(pinned::Trigger, CpuIndex)>,
    drawn: (u32, u16),
) -> bool {
    let p = &PERIODIC;
    let to = me.index();
    let (Some(from), Some(step)) = (
        CpuIndex::new(victim.cpu as usize),
        setup.plan.step(to.get(), victim.level),
    ) else {
        return false;
    };
    let (Some(source_queue), Some(destination_queue)) =
        (QUEUES.get(from.get()), QUEUES.get(to.get()))
    else {
        return false;
    };
    if from == to {
        return false;
    }
    let locked = if from.get() < to.get() {
        published::take_within(source_queue, LOCK_TRIES).and_then(|source| {
            published::take_within(destination_queue, LOCK_TRIES).map(|dest| (source, dest))
        })
    } else {
        published::take_within(destination_queue, LOCK_TRIES).and_then(|dest| {
            published::take_within(source_queue, LOCK_TRIES).map(|source| (source, dest))
        })
    };
    let Some((mut source_guard, mut destination_guard)) = locked else {
        count(&p.contended, 1);
        return false;
    };
    let (source, destination) = (&mut *source_guard, &mut *destination_guard);
    // Under the source's lock (S20).
    if pinned::withdrawn() || !destination.has_room() {
        count(&p.stopped, 1);
        return false;
    }
    let capacity = crate::capacity::current(to.get());
    let census = source.census();
    let mine = load_of(to.get(), &destination.census()).load;
    let theirs = load_of(from.get(), &census).load;
    let cold = source.cold();
    let mut passed = [0u64; 6];
    let candidates = (1..CAPACITY)
        .filter(|&slot| census.waiting & (1 << slot) != 0)
        .filter_map(|slot| {
            match screen(source, slot, (from, to), &step, cold, true) {
                Ok(candidate) => {
                    let weight = balance::scaled(source.weight(slot), capacity);
                    if balance::worth_pulling(mine, theirs, weight, step.crosses_node) {
                        return Some(candidate);
                    }
                    passed[0] += 1;
                }
                Err(Some(why)) => passed[why as usize + 1] += 1,
                Err(None) => {}
            }
            None
        });
    let picked = balance::pick(candidates, false);
    let reasons = [
        &p.even,
        &p.pinned,
        &p.outside,
        &p.unsettled,
        &p.hot,
        &p.unpublished,
    ];
    for (counter, by) in reasons.into_iter().zip(passed) {
        count(counter, by);
    }
    let chosen = picked.and_then(|candidate| {
        let placed = source.record(candidate.slot)?;
        Some((candidate, placed, source.frame(candidate.slot)?))
    });
    let Some((candidate, placed, frame)) = chosen else {
        // What the victim's queue holds now, so that a word gone stale stops naming it.
        let now = published_load(from.get(), source, &census);
        // Whether the word had gone stale (TASKS item 208): as it stands under the source's lock,
        // under which every publication of it is made, before the publication below replaces it,
        // and weighed against the puller's load and capacity the choice used (its review's
        // R208-3). A word republished between the choice and the lock is read in its new form,
        // so such a look is not counted: a lower bound (R208-7).
        let (own_load, own_capacity) = drawn;
        if element(victim.cpu).is_some_and(|word| {
            balance::periodic_stale(word.load(), now, own_load, own_capacity, step.crosses_node)
        }) {
            count_stale(&p.stale, source.left_since_mark());
        }
        publish_as(from.get(), now, setup);
        count(&p.nothing, 1);
        return false;
    };
    // Counted apart from the tests above, as the idle pull counts them ([`Counts::too_soon`]).
    if !source.settled(candidate.slot, step.period) {
        count(&COUNTS.too_soon, 1);
    }
    if !candidate.cold {
        count(&p.hot_taken, 1);
        count(&COUNTS.hot_across, u64::from(!step.shares_cache));
    }
    // **The move onto this processor, inside its timer's trap** (the coordinating session's
    // ruling on TASKS item 99's review: the argument the review could not establish).
    // - **Locks.** Both run-queue locks, taken here in index order with one try each, and, inside
    //   `cpu::move_context`, the move gate after them: the order the run queues' locks keep
    //   (`intuence_sync::threads`, "Locks") and the gate's own documentation and `Moves::relocate`
    //   require (`intuence_sync::contexts`), and the one `migrate` and the idle pull keep. No other
    //   lock is held. The kernel takes each of these with interrupts off, so the timer cannot have
    //   interrupted their holder on this processor: the context this trap interrupted holds none
    //   of them, and this processor's own queue lock, which the tick's step takes next, is free of
    //   this processor. A queue lock held by another processor is not waited for.
    // - **The gate is waited for** (the delta review's D3). It is a ticket lock (`Moves::enter`),
    //   so this trap may queue on it behind another processor's move or scan. The wait is bounded:
    //   every holder holds it with interrupts off, takes no lock under it, and frees it at its
    //   section's end, and tickets are served in order. Every busy processor's timer trap may now
    //   wait so, and B22's figure includes it.
    // - **The line a refused move owes** is written by `periodic` after both locks and the gate
    //   are dropped, still in the trap, under the console's lock: a leaf that every holder takes
    //   with interrupts off, so the trap cannot have interrupted its holder on this processor, and
    //   under which no run-queue lock is taken (`sched::pinned::line`'s documentation).
    // - **Interrupts** are off from the trap's entry to its exit (`off`, from the trap's
    //   `Switch`), so nothing on this processor runs between the checks above, the move and the
    //   step.
    // - **The thread moved is neither running nor this trap's interrupted context.** It is in
    //   the source's census as waiting: declared for balancing, ready and not current there
    //   (`Census::waiting`); its frame is published by its source, which has left its stack
    //   (`screen`'s `cpu::frame_published`, ADR-0020 S5); and the source is another processor
    //   (`from != to`, tested above). The interrupted context is this processor's current one,
    //   in this processor's queue: a thread is in one queue at a time, its location changed only
    //   under both locks (S1). `move_context` adopts the frame into a free slot of this
    //   processor's table of contexts; it does not touch the current context, its trap frame or
    //   the record of the context this processor last switched out.
    // - **The switch decision after the move.** The locks are dropped and `periodic` returns;
    //   `sched::on_tick` then takes this processor's queue lock for the tick's step
    //   (`with_queue`), which sees the moved thread as one more ready thread with the lag it
    //   carried (`arrive`). The step may switch to it by its pass, as to any ready thread, and the
    //   trap's exit resumes its adopted frame; or it keeps the interrupted context. That is the
    //   path a thread made ready here takes, and a wake-up for it finds it here, since its
    //   record's location followed under both locks.
    let moved = super::carry(
        off,
        placed.record(),
        candidate.slot,
        frame,
        (from, &mut *source),
        (to, &mut *destination),
    );
    publish(from.get(), source, setup);
    publish(to.get(), destination, setup);
    drop((source_guard, destination_guard));
    match super::moved_or_why(moved, |trigger| {
        if pinned::enter(trigger) {
            *owed = Some((trigger, to));
        }
    }) {
        Ok(_) => {
            count(&p.pulls, 1);
            count(&p.pulls_across_nodes, u64::from(step.crosses_node));
            true
        }
        Err(Unmoved::TryLater) => {
            count(&p.nothing, 1);
            false
        }
        Err(_) => {
            count(&p.refused, 1);
            false
        }
    }
}

/// Publishes processor `cpu`'s census, taken under its queue's lock, which the caller holds.
fn publish(cpu: usize, queue: &RunQueue<Placed>, setup: &Setup) {
    publish_as(cpu, published_load(cpu, queue, &queue.census()), setup);
}

/// Publishes `load` as processor `cpu`'s word: [`published_load`] of its queue, taken under that
/// queue's lock, which the caller holds (TASKS item 208's review, R208-6: computed once where a
/// look also compares it).
fn publish_as(cpu: usize, load: Load, setup: &Setup) {
    if let Some(own) = BALANCE.get(cpu) {
        own.publish(cpu, load, &setup.masks.crowded);
    }
}

/// This processor is not idle if it runs a thread: its element says so, for whoever would kick
/// it. One plain load unless it was idle.
#[inline]
fn left_idle(queue: &RunQueue<Placed>, me: ThisCpu<'_>) {
    if queue.busy()
        && let Some(own) = BALANCE.this(me)
    {
        own.leave_idle();
    }
}

/// The tick's step of this processor's queue, with what balancing does at a tick (k1). With no
/// thread on the queue that balancing may take, that is [`ticked`] alone.
#[inline]
pub(super) fn tick(queue: &mut RunQueue<Placed>, interrupted: u64, here: Here<'_>) -> u64 {
    if queue.any_balanced() {
        return tick_balanced(queue, interrupted, here);
    }
    let next = queue.tick(interrupted);
    ticked(queue, here);
    next
}

/// What every tick does for balancing: this processor may send one balancing interrupt again;
/// it is not idle if it runs a thread; and its hints are cleared where they are wrong, a census
/// published first if its word still names a thread that is no longer there.
#[inline(never)]
fn ticked(queue: &RunQueue<Placed>, here: Here<'_>) {
    let me = cpu::this_cpu(here);
    timer::balance_tick(me);
    left_idle(queue, me);
    let (Some(own), Some(setup)) = (BALANCE.this(me), SETUP.get()) else {
        return;
    };
    let index = me.index().get();
    if own.load().waiting != 0 && !queue.any_balanced() {
        own.publish(
            index,
            published_load(index, queue, &queue.census()),
            &setup.masks.crowded,
        );
    }
    own.settle(index, &setup.masks);
}

/// The tick on a queue that holds a thread balancing may take: the cache-hot judgement before
/// the step, so that a thread that waited the whole of the last tick is named; the step; the
/// mark; and the kick.
#[inline(never)]
fn tick_balanced(queue: &mut RunQueue<Placed>, interrupted: u64, here: Here<'_>) -> u64 {
    let now = rdtsc();
    let was = queue.current();
    queue.judge(now, window());
    let next = queue.tick(interrupted);
    queue.mark(now);
    ticked(queue, here);
    if kick(queue, here, was) {
        count(&COUNTS.kicks_tick, 1);
    }
    next
}

/// The reschedule upcall's step (k2): `RunQueue::preempt_for_wake`, and, on a queue that holds a
/// thread balancing may take, the cache-hot judgement and the kick. An ask arrives here: the
/// step switches nothing, and the kick publishes and tells an idle processor.
#[inline]
pub(super) fn rescheduled(queue: &mut RunQueue<Placed>, interrupted: u64, here: Here<'_>) -> u64 {
    if queue.any_balanced() {
        return rescheduled_balanced(queue, interrupted, here);
    }
    let next = queue.preempt_for_wake(interrupted);
    left_idle(queue, cpu::this_cpu(here));
    next
}

#[inline(never)]
fn rescheduled_balanced(queue: &mut RunQueue<Placed>, interrupted: u64, here: Here<'_>) -> u64 {
    let was = queue.current();
    let next = queue.preempt_for_wake(interrupted);
    queue.judge(rdtsc(), window());
    left_idle(queue, cpu::this_cpu(here));
    if kick(queue, here, was) {
        count(&COUNTS.kicks_upcall, 1);
    }
    next
}

/// A thread balancing may take was made ready on processor `cpu`'s queue by this processor, in
/// thread context or from a handler, inside an interrupts-off section (k3: a wake-up; k4: a
/// spawn). If `cpu` is this processor, it looks for an idle one to kick. Out of line: the
/// wake-up's own path tests the record's declaration and nothing else.
///
/// The rate is asked first: a processor that has sent its one balancing interrupt for this tick
/// does none of the rest, and its next tick publishes and kicks (the review's R98-9). So a
/// thread that makes others ready in a loop pays, each time after the first, this processor's
/// index, a compare and one load of its rate's flag.
#[cold]
#[inline(never)]
pub(super) fn made_ready_here(cpu: u32, here: Here<'_>) {
    let me = cpu::this_cpu(here);
    if u32::try_from(me.index().get()) != Ok(cpu) || timer::balance_spent(me) {
        return;
    }
    let Some(queue) = QUEUES.this(me) else {
        return;
    };
    let mut queue = queue.lock();
    if !queue.any_balanced() {
        return;
    }
    let was = queue.current();
    queue.judge(rdtsc(), window());
    if kick(&mut queue, here, was) {
        count(&COUNTS.kicks_here, 1);
    }
}

/// The cache-hot window in TSC ticks; unreachable while balancing is not set up, so nothing is
/// then judged cold.
fn window() -> u64 {
    SETUP.get().map_or(u64::MAX, |setup| setup.window)
}

/// The idle kick (ADR-0020 S7.2), by the processor whose queue holds the thread: publishes this
/// processor's census, and, if it runs something and a thread balancing may take is ready beside
/// it and lendable, sends the nearest idle processor one reschedule interrupt. `true` if one was
/// sent. `queue` is this processor's, locked by the caller; `was` is the slot that ran before the
/// step the caller just made, or the running slot if it made none.
///
/// **Publication first.** This processor's own leaving frame is published before anything is
/// counted (`cpu::publish_leaving_here`): the caller is one of its scheduler's upcalls or a
/// thread of its own with interrupts off, so it has left that frame's stack. After it, every
/// thread that is ready and not running here has its frame in its slot, but the one the step
/// just switched out, which this trap is still on: that one is not counted, since a kick for it
/// would spend the tick's one interrupt on a frame no puller can take.
///
/// **Lendable** is judged level by level, by the tests a pull made at that level would apply
/// (the reviews' R98-8 and D98-8): a waiting thread no count pins, settled for the level's period
/// (S10's move rate), and not cache-hot unless the level shares this processor's last-level
/// cache.
///
/// **Who is told.** The nearest processor whose idle flow has published that it is idle, that
/// takes part in moves and has capacity, at a level at which some thread here is lendable.
///
/// The interrupt is sent under this queue's lock, which the upcall holds for its whole step: one
/// write of a register, which waits for nothing.
fn kick(queue: &mut RunQueue<Placed>, here: Here<'_>, was: usize) -> bool {
    let Some(setup) = SETUP.get() else {
        return false;
    };
    let me = cpu::this_cpu(here);
    let index = me.index().get();
    let (Some(own), Some(levels), Ok(mine)) = (
        BALANCE.this(me),
        setup.levels.get(index),
        u32::try_from(index),
    ) else {
        return false;
    };
    cpu::publish_leaving_here(here);
    let census = queue.census();
    let load = published_load(index, queue, &census);
    let out = if queue.current() == was || was >= CAPACITY {
        0
    } else {
        1u16 << was
    };
    let unpinned = (1..CAPACITY)
        .filter(|&slot| (census.waiting & !out) & (1 << slot) != 0)
        .filter(|&slot| {
            queue
                .record(slot)
                .is_some_and(|placed| placed.record().pins() == 0)
        })
        .fold(0u16, |unpinned, slot| unpinned | (1 << slot));
    let cold = queue.cold();
    // For each level, whether a pull made at it would take a thread from here.
    let mut open = [false; LEVELS];
    for (level, at_level) in open.iter_mut().enumerate().take(levels.len()) {
        if let Some(step) = setup.plan.step(index, level) {
            *at_level = (1..CAPACITY).any(|slot| {
                unpinned & (1 << slot) != 0
                    && queue.settled(slot, step.period)
                    && (step.shares_cache || cold & (1 << slot) != 0)
            });
        }
    }
    if !queue.busy() || !open.contains(&true) || !setup.takes_part(index) || pinned::withdrawn() {
        own.publish(index, load, &setup.masks.crowded);
        return false;
    }
    let target = published::publish_then_find_idle(
        mine,
        own,
        load,
        &setup.masks,
        levels,
        element,
        |cpu, level| {
            setup.takes_part(cpu as usize)
                && crate::capacity::current(cpu as usize) != 0
                && open.get(level).copied().unwrap_or(false)
        },
    );
    let apic_id = target
        .and_then(|cpu| CpuIndex::new(cpu as usize))
        .and_then(CpuIndex::apic_id);
    let Some(apic_id) = apic_id else {
        count(&COUNTS.kicks_nobody_idle, 1);
        return false;
    };
    if timer::send_balance_ipi(me, apic_id) {
        queue.note_sent();
        true
    } else {
        count(&COUNTS.kicks_over_rate, 1);
        false
    }
}
