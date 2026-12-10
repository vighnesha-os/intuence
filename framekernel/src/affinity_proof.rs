//! The boot proof "affinity" (ADR-0020 S11, S23; TASKS item 100; Refuse): no thread of the proof
//! is ever switched in outside its hard affinity; an affinity change moves its thread into the new
//! one, changes it in place, or is refused with nothing changed; and both movers refuse a processor
//! outside it.
//!
//! On every machine with two or more processors taking part in moves, after "load balancing". The
//! source, `src`, is the second processor that takes part; the boot processor is `bsp`.
//!
//! - **Directed** (every machine). Six threads spawned movable on `src`, not declared for
//!   balancing, so no pull takes them. The boot flow changes one's affinity to `bsp` alone, a
//!   second's to the set of `bsp`, and, where the plan has a group of two or more processors that
//!   leaves `src` out, a third's to that group: each must be moved at once into its affinity. A
//!   fourth's becomes the set of `src` and `bsp`, which holds its processor: changed in place. Then
//!   `migrate` is asked to move the first two back to `src`, and must refuse
//!   ([`sched::Unmoved::Affinity`]): they wait on `bsp` while the boot flow runs there, so each is
//!   ready when asked. A fifth thread blocks: a change that would move it is refused as not ready,
//!   and leaves its affinity as it was. The sixth asks a change of itself, which would move it off
//!   the processor it runs on, and must be refused as not ready, its affinity unchanged. An empty
//!   set is refused. Last, the first two are changed to any processor, in place, which gives the
//!   second's set back.
//! - **Pulls** (every machine with balancing set up). Threads declared for balancing, each with a
//!   hard affinity of a set, spawned together on one processor of that set, so that idle
//!   processors look at them. The boot processor never makes an idle pass (TASKS item 98's Q11). Its
//!   periodic pulls (TASKS item 99) could take none of them: it is in no set but the two-processor
//!   one, where its threads start on it.
//!   - On two processors the set is `{bsp}` and they start there: the other processor must pass
//!     them over.
//!   - On three the set is `{src}` and they start there: the third processor must pass them over.
//!   - On four or more the set is `src` and the processor nearest it, `next`, and they start on
//!     `src`: `next` must take at least one, and the processors outside the set must pass them
//!     over.
//!
//!   A pass-over is counted by the pull ("outside their hard affinity", in `pull::COUNTS`), and at
//!   least one is required: one count over the machine, not one from each processor outside the
//!   set.
//!
//! **The count** (the coordinating session's ruling Q9). Each thread runs its loop with interrupts
//! off, so that nothing but its own yields, blocks and interrupt windows switches it out; after
//! each of those it reads, in that section, the processor it runs on and asks whether its own hard
//! affinity allows it (`sched::affinity::allows_running`). A switch-in outside is counted. The
//! switch path pays nothing. The blocked thread checks once, after its wake-up.
//!
//! **Passes when:** no switch-in outside; every move and refusal above met, each waited for with a
//! budget of seconds (ADR-0013 R1 (b)); the pass-over and the pull into the set where required;
//! the heap, the free frames and the stacks back where they were, no interned set still held
//! (A5), and the machine settled before and after.
//!
//! **Not run, and passed,** where fewer than two processors take part in moves, and where moves are
//! withdrawn (pinned mode, S20): no thread moves there, so none runs outside its hard affinity,
//! and a Withdraw proof's failure does not become this one's (the review's F2).
//!
//! **What it does not show** (Q9): switch-ins of threads other than its own, which rest on the
//! movers' checks that its controls break; and anything about soft affinity, which is not built
//! (Q8).
#![forbid(unsafe_code)]

use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::fmt::Write;
use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use intuence_frame::sync::SpinLock;

use crate::affinity::Hard;
use crate::console::Console;
use crate::cpu::{self, CpuIndex};
use crate::sched::affinity::{self as affinity, Changed, Unchanged, Wanted};
use crate::sched::{self, ThreadRef, Unmoved, pull};
use crate::smp::Online;
use crate::wait::WaitQueue;

/// Seconds a step waits for what it needs (ADR-0013 R1 (b)): far above any load seen.
const BUDGET_SECONDS: u64 = 10;
/// Seconds the pull phase waits for its pass-overs and its pull into the set, as delivery's pulled
/// phase waits for its crossing: on the large emulated machines a pull can take seconds to come.
const PULL_SECONDS: u64 = 30;

/// What a proof thread does.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Role {
    /// Yields in a loop, checking each switch-in.
    Yielder,
    /// Blocks until the phase ends.
    Blocker,
    /// Asks a change of its own affinity that would move it, then yields as a [`Role::Yielder`].
    SelfChanger,
}

/// One proof thread's place.
struct Slot {
    role: Role,
    /// Its name, which it publishes once it runs.
    name: SpinLock<Option<ThreadRef>>,
}

/// What the proof's threads share with the boot flow, through [`SHARED`].
struct Shared {
    online: Online,
    threads: Vec<Slot>,
    /// The processor a [`Role::SelfChanger`] asks to be pinned to.
    target: CpuIndex,
    /// The processor whose switch-ins the pull phase counts: where its set lets a pull take a
    /// thread. `None` in the directed phase and on two processors.
    partner: Option<CpuIndex>,
    stop: AtomicBool,
    started: AtomicU64,
    ended: AtomicU64,
    /// Switch-ins checked, and those outside the thread's hard affinity.
    checked: AtomicU64,
    outside: AtomicU64,
    /// Switch-ins on [`Shared::partner`].
    on_partner: AtomicU64,
    /// The self-changer's answer: 0 not yet asked, 1 refused as not ready, 2 anything else.
    self_answer: AtomicU64,
    /// Where the blocker blocks.
    gate: WaitQueue,
}

static SHARED: SpinLock<Option<Arc<Shared>>> = SpinLock::new(None);

fn shared() -> Option<Arc<Shared>> {
    cpu::without_interrupts(|| SHARED.lock().clone())
}

fn set_shared(value: Option<Arc<Shared>>) {
    cpu::without_interrupts(|| *SHARED.lock() = value);
}

/// Checks the switch-in just made: whether the running thread's hard affinity allows the
/// processor it runs on. In the caller's interrupts-off section.
fn check(shared: &Shared, me: Option<ThreadRef>) {
    let Some(me) = me else {
        return;
    };
    let here = cpu::without_interrupts_here(|here| cpu::this_cpu(here).index());
    shared.checked.fetch_add(1, Ordering::Relaxed);
    if !affinity::allows_running(me, here) {
        shared.outside.fetch_add(1, Ordering::Relaxed);
    }
    if shared.partner == Some(here) {
        shared.on_partner.fetch_add(1, Ordering::Relaxed);
    }
}

/// A proof thread: see the module documentation, "The count".
extern "sysv64" fn affinity_thread(index: u64) -> ! {
    let Some(shared) = shared() else {
        sched::finish(|| {});
    };
    let named = sched::current_thread();
    let Some(slot) = usize::try_from(index)
        .ok()
        .and_then(|i| shared.threads.get(i))
    else {
        sched::finish(move || drop(shared));
    };
    cpu::without_interrupts(|| *slot.name.lock() = named);
    shared.started.fetch_add(1, Ordering::AcqRel);
    match slot.role {
        Role::Blocker => {
            shared
                .gate
                .wait_until(|| shared.stop.load(Ordering::Acquire));
            // Where its refused change left it (the review of TASKS item 100, F6).
            cpu::without_interrupts(|| check(&shared, named));
        }
        Role::Yielder | Role::SelfChanger => cpu::without_interrupts(|| {
            check(&shared, named);
            if slot.role == Role::SelfChanger
                && let Some(me) = named
            {
                let answer =
                    affinity::set_affinity(me, Wanted::Pinned(shared.target), &shared.online);
                // Refused, and nothing changed (the review of TASKS item 100, F6).
                let refused = answer == Err(Unchanged::Unmoved(Unmoved::NotReady))
                    && affinity::hard_of(me) == Some(Hard::Any);
                shared
                    .self_answer
                    .store(if refused { 1 } else { 2 }, Ordering::Release);
            }
            while !shared.stop.load(Ordering::Acquire) {
                sched::yield_now();
                check(&shared, named);
                cpu::interrupt_window();
                check(&shared, named);
            }
        }),
    }
    // The end is counted inside `finish`, which has by then counted this thread as ending: the boot
    // flow settles as soon as it sees the last end, and the settle must wait for the thread's exit
    // (TASKS item 79). Counted before it, as it was until TASKS item 249, a thread switched out in
    // between exited after the last settle, and its stack stayed kept for reuse: its frames never
    // came back to the count below.
    sched::finish(move || {
        shared.ended.fetch_add(1, Ordering::AcqRel);
        drop(shared);
    })
}

/// The name of thread `i`, once it has published it.
fn name(shared: &Shared, i: usize) -> Option<ThreadRef> {
    shared
        .threads
        .get(i)
        .and_then(|slot| cpu::without_interrupts(|| *slot.name.lock()))
}

/// Asks `change` of the thread until it gives an answer `done` accepts, or the budget is spent;
/// the last answer. Between tries the boot flow yields, so the thread's processor can switch it
/// out (a running thread is refused as not ready, a frame being switched out as `TryLater`). A
/// try that is refused moves nothing, and one that is not ends the tries, so the thread is moved
/// at most once.
fn until<T>(tsc_hz: u64, seconds: u64, change: impl Fn() -> T, done: impl Fn(&T) -> bool) -> T {
    let start = cpu::rdtsc();
    let budget = tsc_hz.saturating_mul(seconds);
    loop {
        let answer = change();
        if done(&answer) || cpu::rdtsc().wrapping_sub(start) > budget {
            return answer;
        }
        sched::yield_now();
    }
}

/// What the directed phase found.
struct Directed {
    pinned: bool,
    set: bool,
    /// `None` where no group leaves `src` out.
    group: Option<(u32, bool)>,
    in_place: bool,
    refused_back: [bool; 2],
    blocked_refused: bool,
    self_refused: bool,
    /// The empty set refused, and the first two changed back to any processor in place.
    empty_refused: bool,
    outside: u64,
    checked: u64,
}

/// The directed phase (the module documentation).
fn directed(online: &Online, src: CpuIndex, bsp: CpuIndex, tsc_hz: u64) -> Option<Directed> {
    let roles = [
        Role::Yielder,
        Role::Yielder,
        Role::Yielder,
        Role::Yielder,
        Role::Blocker,
        Role::SelfChanger,
    ];
    let shared = Arc::new(Shared {
        online: online.clone(),
        threads: roles
            .iter()
            .map(|&role| Slot {
                role,
                name: SpinLock::new(None),
            })
            .collect(),
        target: bsp,
        partner: None,
        stop: AtomicBool::new(false),
        started: AtomicU64::new(0),
        ended: AtomicU64::new(0),
        checked: AtomicU64::new(0),
        outside: AtomicU64::new(0),
        on_partner: AtomicU64::new(0),
        self_answer: AtomicU64::new(0),
        gate: WaitQueue::new(),
    });
    set_shared(Some(shared.clone()));
    let total = roles.len() as u64;
    let spawned = (0..total).all(|i| sched::spawn_movable(src, affinity_thread, i).is_ok());
    let all_named = || (0..roles.len()).all(|i| name(&shared, i).is_some());
    sched::yield_until(
        || shared.started.load(Ordering::Acquire) == total && all_named(),
        tsc_hz,
        BUDGET_SECONDS,
    );
    let found = spawned && all_named();
    let result =
        found.then(|| {
            let thread = |i| name(&shared, i);
            let moved_into = |answer: &Result<Changed, Unchanged>,
                              want: &dyn Fn(CpuIndex) -> bool| {
                matches!(answer, Ok(Changed::Moved(to)) if want(*to))
            };
            let settled_answer = |answer: &Result<Changed, Unchanged>| {
                !matches!(
                    answer,
                    Err(Unchanged::Unmoved(
                        Unmoved::NotReady
                            | Unmoved::TryLater
                            | Unmoved::Moving
                            | Unmoved::QueueFull
                    ))
                )
            };
            let change = |i: usize, wanted: Wanted<'_>| {
                thread(i).map_or(Err(Unchanged::Unmoved(Unmoved::Gone)), |t| {
                    until(
                        tsc_hz,
                        BUDGET_SECONDS,
                        || affinity::set_affinity(t, wanted, online),
                        settled_answer,
                    )
                })
            };
            let bsp_index = u32::try_from(bsp.get()).unwrap_or(u32::MAX);
            let src_index = u32::try_from(src.get()).unwrap_or(u32::MAX);
            let pinned = moved_into(&change(0, Wanted::Pinned(bsp)), &|to| to == bsp)
                && thread(0).is_some_and(|t| sched::queued_on(t, bsp));
            let set = moved_into(&change(1, Wanted::Set(&[bsp_index])), &|to| to == bsp)
                && thread(1).is_some_and(|t| sched::queued_on(t, bsp));
            let group = online
                .cpus()
                .iter()
                .map(|cpu| cpu.get())
                .filter(|&cpu| cpu != src.get())
                .find_map(|cpu| pull::group_without(cpu, src_index))
                .map(|g| {
                    let answer = change(2, Wanted::Group(g));
                    let inside = |to: CpuIndex| {
                        u32::try_from(to.get()).is_ok_and(|to| pull::group_holds(g, to))
                    };
                    (g, moved_into(&answer, &inside))
                });
            let in_place = change(3, Wanted::Set(&[src_index, bsp_index])) == Ok(Changed::InPlace)
                && thread(3).is_some_and(|t| sched::queued_on(t, src));
            // The first two wait on `bsp` while the boot flow runs there: each is ready when asked.
            let back = |i: usize| {
                thread(i).is_some_and(|t| {
                    until(
                        tsc_hz,
                        BUDGET_SECONDS,
                        || sched::migrate(t, src, online),
                        |answer| {
                            !matches!(
                                answer,
                                Err(Unmoved::NotReady | Unmoved::TryLater | Unmoved::Moving)
                            )
                        },
                    )
                    .err()
                        == Some(Unmoved::Affinity)
                })
            };
            let refused_back = [back(0), back(1)];
            let blocker = thread(4);
            sched::yield_until(
                || blocker.is_some_and(|t| sched::blocked_on(t, src)),
                tsc_hz,
                BUDGET_SECONDS,
            );
            let blocked_refused = blocker.is_some_and(|t| {
                sched::blocked_on(t, src)
                    && affinity::set_affinity(t, Wanted::Pinned(bsp), online)
                        == Err(Unchanged::Unmoved(Unmoved::NotReady))
                    && affinity::hard_of(t) == Some(Hard::Any)
            });
            sched::yield_until(
                || shared.self_answer.load(Ordering::Acquire) != 0,
                tsc_hz,
                BUDGET_SECONDS,
            );
            let self_refused = shared.self_answer.load(Ordering::Acquire) == 1;
            let empty_refused = thread(3).is_some_and(|t| {
                affinity::set_affinity(t, Wanted::Set(&[]), online) == Err(Unchanged::Empty)
            });
            // Any processor holds each one's own: in place, and the second gives its set back.
            let any_in_place = [0, 1].iter().all(|&i| {
                thread(i).is_some_and(|t| {
                    affinity::set_affinity(t, Wanted::Any, online) == Ok(Changed::InPlace)
                })
            });
            (
                pinned,
                set,
                group,
                in_place,
                refused_back,
                blocked_refused,
                self_refused,
                empty_refused && any_in_place,
            )
        });
    shared.stop.store(true, Ordering::Release);
    shared.gate.wake_all();
    sched::yield_until(
        || shared.ended.load(Ordering::Acquire) == shared.started.load(Ordering::Acquire),
        tsc_hz,
        BUDGET_SECONDS,
    );
    set_shared(None);
    let (outside, checked) = (
        shared.outside.load(Ordering::Acquire),
        shared.checked.load(Ordering::Acquire),
    );
    let ended = shared.ended.load(Ordering::Acquire) == total;
    drop(shared);
    let (pinned, set, group, in_place, refused_back, blocked_refused, self_refused, empty_refused) =
        result?;
    ended.then_some(Directed {
        pinned,
        set,
        group,
        in_place,
        refused_back,
        blocked_refused,
        self_refused,
        empty_refused,
        outside,
        checked,
    })
}

/// What the pull phase found.
struct Pulls {
    threads: usize,
    /// The threads spawned, started and ended: every one, for the phase to count.
    spawned: u64,
    started: u64,
    ended: u64,
    set: Vec<u32>,
    start: CpuIndex,
    partner: Option<CpuIndex>,
    /// Whether a processor outside the set pulls.
    outsider: bool,
    passed_over: u64,
    on_partner: u64,
    outside: u64,
    checked: u64,
    waited_ms: u64,
}

/// The pull phase (the module documentation).
fn pulls(online: &Online, cpus: &[CpuIndex], tsc_hz: u64) -> Option<Pulls> {
    let index = |cpu: CpuIndex| u32::try_from(cpu.get()).unwrap_or(u32::MAX);
    let (start, partner, set) = match cpus {
        [bsp, _] => (*bsp, None, alloc::vec![index(*bsp)]),
        // On three, the set of the source alone, so that the third processor, which pulls,
        // passes them over (the review of TASKS item 100, F6).
        [_, src, _] => (*src, None, alloc::vec![index(*src)]),
        [bsp, src, _, _, ..] => {
            let next = affinity::nearest_to(*src, *bsp, online)?;
            (*src, Some(next), alloc::vec![index(*src), index(next)])
        }
        _ => return None,
    };
    // Every processor but the boot processor makes idle passes (TASKS item 98's Q11).
    let outsider = cpus.iter().skip(1).any(|&cpu| !set.contains(&index(cpu)));
    let count = if partner.is_some() { 6 } else { 4 };
    let shared = Arc::new(Shared {
        online: online.clone(),
        threads: (0..count)
            .map(|_| Slot {
                role: Role::Yielder,
                name: SpinLock::new(None),
            })
            .collect(),
        target: start,
        partner,
        stop: AtomicBool::new(false),
        started: AtomicU64::new(0),
        ended: AtomicU64::new(0),
        checked: AtomicU64::new(0),
        outside: AtomicU64::new(0),
        on_partner: AtomicU64::new(0),
        self_answer: AtomicU64::new(0),
        gate: WaitQueue::new(),
    });
    set_shared(Some(shared.clone()));
    let passed_before = pull::COUNTS.outside.load(Ordering::Relaxed);
    let spawned = (0..count as u64)
        .filter(|&i| affinity::spawn_balanced_in(start, affinity_thread, i, &set).is_ok())
        .count() as u64;
    // Every thread running before the phase is judged: a pass-over can come at once, before the
    // last has started.
    sched::yield_until(
        || shared.started.load(Ordering::Acquire) == spawned,
        tsc_hz,
        BUDGET_SECONDS,
    );
    let passed = || {
        pull::COUNTS
            .outside
            .load(Ordering::Relaxed)
            .wrapping_sub(passed_before)
    };
    let began = cpu::rdtsc();
    sched::yield_until(
        || {
            (!outsider || passed() > 0)
                && (partner.is_none() || shared.on_partner.load(Ordering::Relaxed) > 0)
        },
        tsc_hz,
        PULL_SECONDS,
    );
    let waited_ms = cpu::rdtsc().wrapping_sub(began) / (tsc_hz / 1000).max(1);
    shared.stop.store(true, Ordering::Release);
    sched::yield_until(
        || shared.ended.load(Ordering::Acquire) == spawned,
        tsc_hz,
        BUDGET_SECONDS,
    );
    set_shared(None);
    let found = Pulls {
        threads: count,
        spawned,
        started: shared.started.load(Ordering::Acquire),
        ended: shared.ended.load(Ordering::Acquire),
        set,
        start,
        partner,
        outsider,
        passed_over: passed(),
        on_partner: shared.on_partner.load(Ordering::Acquire),
        outside: shared.outside.load(Ordering::Acquire),
        checked: shared.checked.load(Ordering::Acquire),
        waited_ms,
    };
    drop(shared);
    Some(found)
}

/// The processors that take part in moves, ascending.
fn taking_part(online: &Online) -> Vec<CpuIndex> {
    online
        .cpus()
        .iter()
        .copied()
        .filter(|&cpu| online.takes_part_in_moves(cpu))
        .collect()
}

/// CPU indexes, as a line names them.
fn named(set: &[u32]) -> String {
    let mut out = String::new();
    for (k, cpu) in set.iter().enumerate() {
        let _ = write!(out, "{}{cpu}", if k == 0 { "" } else { ", " });
    }
    out
}

/// The proof (the module documentation). The boot flow, after "load balancing".
pub(crate) fn prove(com1: &mut Console, online: &Online, tsc_hz: u64) -> bool {
    let cpus = taking_part(online);
    let (Some(&bsp), Some(&src)) = (cpus.first(), cpus.get(1)) else {
        let _ = writeln!(
            com1,
            "intuence-kernel: scheduler: affinity: fewer than two processors take part in moves ({}): not run",
            cpus.len()
        );
        return true;
    };
    // With moves withdrawn (pinned mode, S20), no thread moves, so none can run outside its hard
    // affinity: the proof does not run, and passes, so that a Withdraw proof's failure does not
    // become this Refuse proof's (the review of TASKS item 100, F2).
    if sched::pinned::withdrawn() {
        let _ = writeln!(
            com1,
            "intuence-kernel: scheduler: affinity: moves withdrawn: not run; no thread moves, so none runs outside its hard affinity"
        );
        return true;
    }
    let settled = sched::settle(tsc_hz);
    let counts = || sched::held(crate::memory::stats());
    let before = counts();
    let sets_before = affinity::sets_in_use();

    let directed = directed(online, src, bsp, tsc_hz);
    let _ = sched::settle(tsc_hz);
    let directed_ok = directed.as_ref().is_some_and(|d| {
        d.pinned
            && d.set
            && d.group.is_none_or(|(_, moved)| moved)
            && d.in_place
            && d.refused_back == [true, true]
            && d.blocked_refused
            && d.self_refused
            && d.empty_refused
            && d.outside == 0
            && d.checked > 0
    });
    match &directed {
        Some(d) => {
            let group = match d.group {
                Some((g, moved)) => alloc::format!(
                    "a group of the plan leaving out CPU {} (group {g}) moved {moved}",
                    src.get()
                ),
                None => alloc::format!(
                    "no group of the plan of two or more leaves out CPU {}: not exercised",
                    src.get()
                ),
            };
            let _ = writeln!(
                com1,
                "intuence-kernel: scheduler: affinity: directed: six threads movable on CPU {}: pinned to CPU {} moved there {}; a set of CPU {} moved there {}; {group}; a set of CPUs {} and {} changed in place {}; moved back out of their affinity, refused (outside its hard affinity) {} and {}; a blocked thread's change refused (not ready) {}; a running thread's change of its own refused (not ready) {}; an empty set refused, and the first two changed to any processor in place, {}; switch-ins outside their hard affinity {} of {}{}",
                src.get(),
                bsp.get(),
                d.pinned,
                bsp.get(),
                d.set,
                src.get(),
                bsp.get(),
                d.in_place,
                d.refused_back[0],
                d.refused_back[1],
                d.blocked_refused,
                d.self_refused,
                d.empty_refused,
                d.outside,
                d.checked,
                if directed_ok {
                    ""
                } else {
                    ": scheduler failed"
                }
            );
        }
        None => {
            let _ = writeln!(
                com1,
                "intuence-kernel: scheduler: affinity: directed: its six threads were not all spawned, started and ended on CPU {}: scheduler failed",
                src.get()
            );
        }
    }

    // Without balancing set up (no domains), no processor pulls: the directed phase still runs
    // (the review of TASKS item 100, F2).
    let balancing = pull::is_set_up();
    let pulls = if balancing {
        pulls(online, &cpus, tsc_hz)
    } else {
        None
    };
    let pulls_ok = !balancing
        || pulls.as_ref().is_some_and(|p| {
            p.spawned == p.threads as u64
                && p.started == p.spawned
                && p.ended == p.spawned
                && (!p.outsider || p.passed_over > 0)
                && (p.partner.is_none() || p.on_partner > 0)
                && p.outside == 0
                && p.checked > 0
        });
    match &pulls {
        Some(p) => {
            let partner = match p.partner {
                Some(partner) => alloc::format!(
                    "switch-ins on CPU {}, the set's processor that pulls, {} (required)",
                    partner.get(),
                    p.on_partner
                ),
                None => String::from("no processor of the set pulls"),
            };
            let _ = writeln!(
                com1,
                "intuence-kernel: scheduler: affinity: pulls: {} threads declared for balancing in the set of CPUs {} on CPU {} (spawned {}, started {}, ended {}); after {} ms, looks that passed one over as outside its hard affinity {} ({}); {partner}; switch-ins outside their hard affinity {} of {}{}",
                p.threads,
                named(&p.set),
                p.start.get(),
                p.spawned,
                p.started,
                p.ended,
                p.waited_ms,
                p.passed_over,
                if p.outsider {
                    "required: a processor outside the set pulls"
                } else {
                    "not required: no processor outside the set pulls"
                },
                p.outside,
                p.checked,
                if pulls_ok { "" } else { ": scheduler failed" }
            );
        }
        None if !balancing => {
            let _ = writeln!(
                com1,
                "intuence-kernel: scheduler: affinity: pulls: balancing is not set up, so no processor pulls: not run"
            );
        }
        None => {
            let _ = writeln!(
                com1,
                "intuence-kernel: scheduler: affinity: pulls: no set to start them in (no processor near CPU {} takes part): scheduler failed",
                cpus.get(1).map_or(0, |cpu| cpu.get())
            );
        }
    }

    // What the pull phase found is dropped before the heap is counted again: its set is on it.
    drop(pulls);
    let settled_after = sched::settle(tsc_hz);
    sched::yield_until(|| counts().is_back_to(&before), tsc_hz, 2);
    let after = counts();
    let back = after.is_back_to(&before);
    let sets_back = affinity::sets_in_use() == sets_before && sets_before == 0;
    let ok =
        directed_ok && pulls_ok && back && sets_back && settled.is_ok() && settled_after.is_ok();
    let _ = writeln!(
        com1,
        "intuence-kernel: scheduler: affinity: directed {directed_ok}, pulls {pulls_ok}; heap, frames and stacks back {back}; interned sets held afterwards none {sets_back}; settled {} and {}{}{}",
        settled.is_ok(),
        settled_after.is_ok(),
        after.since(&before),
        if ok { "" } else { ": scheduler failed" }
    );
    ok
}
