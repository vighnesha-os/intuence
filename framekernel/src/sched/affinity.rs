//! Hard affinity in the scheduler (ADR-0020 S11; TASKS item 100): what the movers ask of a thread's
//! record, and the machine's one table of interned sets. The value and the table's logic are
//! `crate::affinity`'s, pure and host-tested.
//!
//! # Who reads and writes it
//!
//! A thread's hard affinity is written by its spawner before its push, and afterwards only under
//! the lock of the run queue that holds the thread, by an affinity change. The movers,
//! [`super::migrate`] and the idle pull, read it under the source's lock ([`allows`]). Nothing
//! reads it at a switch or a wake-up (S11's cost: none on a switch).
//!
//! # The table's lock
//!
//! [`SETS`]' counts are behind a lock taken with interrupts off, under which no other lock is
//! taken: an affinity change takes it before its queue section and after it, and a reap takes it
//! under the thread table's lock or a queue's, to give back what the thread held. The bitmaps are
//! read without it (`crate::affinity`, "The interned sets").
#![forbid(unsafe_code)]

use intuence_frame::once::SetOnce;
use intuence_frame::sync::SpinLock;
use intuence_frame::sync::threads::{HARD_UNSET, Record};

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

/// What an affinity change asks for (S11): one processor, a group of the balancing plan
/// (`balance::Plan::groups`), a set of CPU indexes, or any processor.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Wanted<'a> {
    Pinned(CpuIndex),
    Group(u32),
    Set(&'a [u32]),
    Any,
}

/// What an affinity change did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Changed {
    /// The thread's processor is in its new affinity: only the value changed.
    InPlace,
    /// The thread was moved into its new affinity, to this processor.
    Moved(CpuIndex),
}

/// Why an affinity change changed nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Unchanged {
    /// The affinity holds no processor (S11: an empty set is refused).
    Empty,
    /// It names a processor or a group the machine does not have.
    Outside,
    /// The table of interned sets is full, or there is none.
    NoRoom,
    /// The thread's processor is outside the new affinity, and the move into it was refused
    /// ([`super::Unmoved`]; `QueueFull` when no member had room).
    Unmoved(super::Unmoved),
}

/// Changes `thread`'s hard affinity to `wanted` (S11; TASKS item 100, the coordinating session's
/// rulings Q6 and Q7).
///
/// - **In place,** when the thread's processor is in the new affinity: the value is stored under
///   the lock of the queue that holds the thread, whatever its state.
/// - **Moved,** when it is not: a directed move, made here, to the member of the new affinity
///   nearest the thread's processor in the domains' tree that takes part in moves and has room
///   (`crate::affinity::nearest`), the new value stored inside the move's critical section
///   ([`super::move_once`]'s `changing`). Every check of a move but the hard affinity's applies.
/// - **Refused, nothing changed,** when that move cannot be made now: the thread is running,
///   blocked, asleep or exiting (`NotReady`), pinned by count or with moves withdrawn (`Pinned`),
///   its frame not yet published (`TryLater`), no member has room (`QueueFull`), or the value
///   itself is refused ([`Unchanged`]). A thread cannot so exclude the processor it runs on.
///
/// So a thread's processor is always in its hard affinity (A2): no mover places it outside, and no
/// change leaves it there. A set's entry is taken before the section and given back after it: the
/// old one's on success, the new one's on refusal. Paced as [`super::migrate`] is: a caller moves
/// a thread at most once per tick of its own processor. Called from thread context or from the
/// boot flow; its section saves and restores interrupts.
pub(crate) fn set_affinity(
    thread: super::ThreadRef,
    wanted: Wanted<'_>,
    online: &crate::smp::Online,
) -> Result<Changed, Unchanged> {
    use super::Unmoved;

    let Some(record) = threads::record(thread.record) else {
        return Err(Unchanged::Unmoved(Unmoved::Gone));
    };
    let count = super::QUEUES.indexes();
    let hard = match wanted {
        Wanted::Pinned(cpu) if cpu.get() < count => {
            Hard::Pinned(u32::try_from(cpu.get()).map_err(|_| Unchanged::Outside)?)
        }
        Wanted::Pinned(_) => return Err(Unchanged::Outside),
        Wanted::Group(group) => {
            let held = (0..count)
                .filter_map(|cpu| u32::try_from(cpu).ok())
                .any(|cpu| super::pull::group_holds(group, cpu));
            if !held {
                return Err(Unchanged::Outside);
            }
            Hard::Group(group)
        }
        Wanted::Set(cpus) => {
            let sets = SETS.get().ok_or(Unchanged::NoRoom)?;
            let taken = without_interrupts(|| sets.counts.lock().take(&sets.bits, cpus));
            match taken {
                Ok(set) => Hard::Set(set),
                Err(crate::affinity::Refused::Empty) => return Err(Unchanged::Empty),
                Err(crate::affinity::Refused::Wide) => return Err(Unchanged::Outside),
                Err(crate::affinity::Refused::Full) => return Err(Unchanged::NoRoom),
            }
        }
        Wanted::Any => Hard::Any,
    };
    let Some(packed) = hard.pack() else {
        if let Hard::Set(set) = hard {
            give_back_set(set);
        }
        return Err(Unchanged::Outside);
    };
    let new_allows = |to: u32| {
        hard.allows(to, super::pull::group_holds, |set, to| {
            SETS.get().is_some_and(|sets| sets.bits.holds(set, to))
        })
    };
    let (result, owed) = crate::cpu::without_interrupts_off(|off| {
        let mut owed = None;
        let mut result = Err(Unchanged::Unmoved(Unmoved::Moving));
        for _ in 0..intuence_frame::sync::threads::WAKE_TRIES {
            let Some(at) = record.location() else {
                result = Err(Unchanged::Unmoved(Unmoved::Gone));
                break;
            };
            let Some(from) = usize::try_from(at.cpu()).ok().and_then(CpuIndex::new) else {
                result = Err(Unchanged::Unmoved(Unmoved::Gone));
                break;
            };
            if new_allows(at.cpu()) {
                result = in_place(record, thread, at, from, packed, hard);
            } else {
                result = directed(
                    off,
                    record,
                    thread,
                    at.cpu(),
                    online,
                    &mut owed,
                    packed,
                    &new_allows,
                );
            }
            if result != Err(Unchanged::Unmoved(Unmoved::Moving)) {
                break;
            }
        }
        if let Ok((Changed::Moved(to), _)) = result {
            let me = crate::cpu::this_cpu(off.here());
            if to != me.index()
                && let Some(apic_id) = to.apic_id()
            {
                crate::timer::send_reschedule_ipi(me, apic_id);
            }
        }
        (result, owed)
    });
    if let Some((trigger, on)) = owed {
        super::pinned::line(trigger, on, "; the thread stays where it is");
    }
    match result {
        Ok((changed, old)) => {
            if let Some(Hard::Set(set)) = Hard::unpack(old) {
                give_back_set(set);
            }
            Ok(changed)
        }
        Err(why) => {
            if let Hard::Set(set) = hard {
                give_back_set(set);
            }
            Err(why)
        }
    }
}

/// [`set_affinity`] in place: the new value stored under the lock of the queue that holds the
/// thread, its location and generation read again under it. The old value, packed, beside the
/// answer.
fn in_place(
    record: &'static Record<threads::State>,
    thread: super::ThreadRef,
    at: intuence_frame::sync::threads::Location,
    from: CpuIndex,
    packed: u32,
    hard: Hard,
) -> Result<(Changed, u32), Unchanged> {
    use super::Unmoved;

    let queue = super::QUEUES
        .get(from.get())
        .ok_or(Unchanged::Unmoved(Unmoved::Gone))?;
    let _held = queue.lock();
    if record.location() != Some(at) {
        return Err(Unchanged::Unmoved(Unmoved::Moving));
    }
    if record.generation() != thread.generation {
        return Err(Unchanged::Unmoved(Unmoved::Stale));
    }
    let old = record.hard();
    if hard.may_move() {
        record.set_movable();
    }
    record.set_hard(packed);
    Ok((Changed::InPlace, old))
}

/// [`set_affinity`]'s directed move: the new affinity's members, nearest `from` first, that take
/// part in moves, each tried until one has room in its queue and its table of contexts. The old
/// value, packed, beside the answer: read by the move under both queue locks, where it stores the
/// new one (the review of TASKS item 100, F3). A move that finds the thread already where it would
/// go, or moved meanwhile, answers `Moving`, so that [`set_affinity`] looks again and may find it
/// inside its new affinity.
#[expect(
    clippy::too_many_arguments,
    reason = "one directed move's whole context, as `move_once` takes it"
)]
fn directed(
    off: intuence_frame::trap::InterruptsOff<'_>,
    record: &'static Record<threads::State>,
    thread: super::ThreadRef,
    from: u32,
    online: &crate::smp::Online,
    owed: &mut Option<(super::pinned::Trigger, CpuIndex)>,
    packed: u32,
    new_allows: &impl Fn(u32) -> bool,
) -> Result<(Changed, u32), Unchanged> {
    use super::Unmoved;

    let count = u32::try_from(super::QUEUES.indexes()).unwrap_or(u32::MAX);
    let levels = super::pull::levels_of(from as usize);
    let mut answer = Err(Unchanged::Unmoved(Unmoved::QueueFull));
    for to in crate::affinity::nearest(from, levels, count) {
        let Some(to) = CpuIndex::new(to as usize) else {
            continue;
        };
        let Ok(index) = u32::try_from(to.get()) else {
            continue;
        };
        if !new_allows(index) || !online.takes_part_in_moves(to) {
            continue;
        }
        let mut replaced = None;
        match super::move_once(
            off,
            record,
            thread,
            to,
            online,
            owed,
            Some((packed, &mut replaced)),
        ) {
            Ok(_) => {
                let Some(old) = replaced else {
                    panic!("a directed move that succeeded did not say what it replaced");
                };
                return Ok((Changed::Moved(to), old));
            }
            // This member's queue or table is full: the next may have room.
            Err(Unmoved::QueueFull | Unmoved::TableFull) => {}
            Err(Unmoved::AlreadyThere) => {
                answer = Err(Unchanged::Unmoved(Unmoved::Moving));
                break;
            }
            Err(why) => {
                answer = Err(Unchanged::Unmoved(why));
                break;
            }
        }
    }
    answer
}

/// As [`super::spawn_balanced`], the thread's hard affinity the set `cpus` (TASKS item 100's
/// proof): its entry is taken first, and given back if the spawn is refused; once queued, the
/// thread holds it until its reap. A spawn onto a processor outside `cpus` is refused (A2; the
/// review of TASKS item 100, F5).
pub(crate) fn spawn_balanced_in(
    cpu: CpuIndex,
    entry: extern "sysv64" fn(u64) -> !,
    arg: u64,
    cpus: &[u32],
) -> Result<usize, Unchanged> {
    if !u32::try_from(cpu.get()).is_ok_and(|index| cpus.contains(&index)) {
        return Err(Unchanged::Outside);
    }
    let sets = SETS.get().ok_or(Unchanged::NoRoom)?;
    let set =
        without_interrupts(|| sets.counts.lock().take(&sets.bits, cpus)).map_err(
            |why| match why {
                crate::affinity::Refused::Empty => Unchanged::Empty,
                crate::affinity::Refused::Wide => Unchanged::Outside,
                crate::affinity::Refused::Full => Unchanged::NoRoom,
            },
        )?;
    let Some(packed) = Hard::Set(set).pack() else {
        give_back_set(set);
        return Err(Unchanged::Outside);
    };
    super::spawn_declared_balanced(cpu, entry, arg, super::Declared::BalancedIn(packed)).map_err(
        |_| {
            give_back_set(set);
            Unchanged::Unmoved(super::Unmoved::QueueFull)
        },
    )
}

/// Whether the running thread `thread`'s hard affinity allows processor `cpu`, which it runs on:
/// the affinity proof's own count of its threads' switch-ins (TASKS item 100, the ruling Q9). Read
/// by the thread itself, in an interrupts-off section, without its queue's lock: while it runs,
/// only an affinity change in place can write the value, and an in-place change keeps its
/// processor allowed, so the old value and the new both answer for `cpu` as its lock would.
pub(crate) fn allows_running(thread: super::ThreadRef, cpu: CpuIndex) -> bool {
    threads::record(thread.record)
        .is_some_and(|record| record.generation() == thread.generation && allows(record, cpu))
}

/// The processor nearest `from` in the domains' tree that takes part in moves and is not `skip`
/// (`crate::affinity::nearest`): the affinity proof's partner for its source, which shares the
/// most with it, so that a pull of a cache-hot thread between them is allowed (S10).
pub(crate) fn nearest_to(
    from: CpuIndex,
    skip: CpuIndex,
    online: &crate::smp::Online,
) -> Option<CpuIndex> {
    let from_index = u32::try_from(from.get()).ok()?;
    let count = u32::try_from(super::QUEUES.indexes()).ok()?;
    crate::affinity::nearest(from_index, super::pull::levels_of(from.get()), count)
        .filter_map(|cpu| CpuIndex::new(cpu as usize))
        .find(|&cpu| cpu != skip && online.takes_part_in_moves(cpu))
}

/// `thread`'s hard affinity as its record holds it, or `None` for a thread gone or a value with no
/// meaning. Read without a lock, so only a hint while anything may change it: the affinity proof's
/// check that a refused change changed nothing (the review of TASKS item 100, F6), made while no
/// other change of that thread is under way.
pub(crate) fn hard_of(thread: super::ThreadRef) -> Option<Hard> {
    threads::record(thread.record)
        .filter(|record| record.generation() == thread.generation)
        .and_then(|record| Hard::unpack(record.hard()))
}

/// How many entries of the interned table some thread holds (A5's check: none once a proof's
/// threads are reaped).
pub(crate) fn sets_in_use() -> usize {
    SETS.get()
        .map_or(0, |sets| without_interrupts(|| sets.counts.lock().in_use()))
}
