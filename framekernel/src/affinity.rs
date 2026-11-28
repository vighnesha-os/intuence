//! Hard affinity (ADR-0020 S11; TASKS item 100): the processors a thread may run on, packed in the
//! 32 bits its record keeps (`origin_sync::threads::Record::hard`); the machine's interned sets of
//! processors; and the order in which an affinity change looks for a processor to move a thread
//! to.
//!
//! Pure: no `unsafe`, no lock, tested on the host. `sched`'s movers, its affinity change and its
//! reap use it; `sched` holds the one table of sets and its lock.
//!
//! # The four kinds (S11)
//!
//! - **Pinned** to one processor, by CPU index. Every kernel thread is, to the processor it was
//!   spawned on, unless its spawner declared it movable (the coordinating session's ruling Q13).
//! - **A group** of the scheduling domains' tree: an index into the balancing plan's groups
//!   (`balance::Plan::groups`), which hold every group of every level once, the whole machine
//!   included where the tree has no level for it.
//! - **A set**: an entry of the interned table ([`Counts`], [`Bits`]).
//! - **Any** processor.
//!
//! Two bits of kind and 30 of payload. [`Hard::unpack`] gives no meaning to a payload past its
//! kind's, nor to `Any` with one, so `origin_sync::threads::HARD_UNSET` (`u32::MAX`) allows no
//! processor.
//!
//! # The interned sets
//!
//! [`SETS`] entries, each a bitmap of the machine's processors and a count of the threads that
//! hold it. Equal sets share an entry. An entry's bitmap is written only while no thread holds it,
//! under the lock of its counts, and read by a mover only for a thread that holds it, under the lock
//! of the run queue that holds that thread. The changer writes the bitmap, then the thread's hard
//! affinity under that queue's lock, so the mover's read comes after the write. A full table
//! refuses a new set, and nothing changes.
#![forbid(unsafe_code)]

use alloc::vec::Vec;
use core::sync::atomic::{AtomicU64, Ordering::Relaxed};

/// Entries of the interned table (the coordinating session's ruling Q12 on TASKS item 100's
/// contract).
pub const SETS: usize = 32;

/// Bits of payload beside the two of kind.
const KIND_SHIFT: u32 = 30;

/// The largest payload: a CPU index, a group index or a set index.
pub const MAX_PAYLOAD: u32 = (1 << KIND_SHIFT) - 1;

/// A thread's hard affinity (the module documentation, "The four kinds").
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hard {
    /// Only this CPU index.
    Pinned(u32),
    /// The processors of this group of the balancing plan.
    Group(u32),
    /// The processors of this entry of the interned table.
    Set(u32),
    /// Every processor.
    Any,
}

impl Hard {
    /// Packed for a record, or `None` for a payload past [`MAX_PAYLOAD`].
    pub const fn pack(self) -> Option<u32> {
        let (kind, payload) = match self {
            Hard::Pinned(cpu) => (0, cpu),
            Hard::Group(group) => (1, group),
            Hard::Set(set) => (2, set),
            Hard::Any => (3, 0),
        };
        if payload > MAX_PAYLOAD {
            return None;
        }
        Some(kind << KIND_SHIFT | payload)
    }

    /// What a record's packed value means, or `None` for one with no meaning: a set index past the
    /// table, or `Any` with a payload (`origin_sync::threads::HARD_UNSET` among them).
    pub const fn unpack(packed: u32) -> Option<Hard> {
        let payload = packed & MAX_PAYLOAD;
        match packed >> KIND_SHIFT {
            0 => Some(Hard::Pinned(payload)),
            1 => Some(Hard::Group(payload)),
            2 if (payload as usize) < SETS => Some(Hard::Set(payload)),
            3 if payload == 0 => Some(Hard::Any),
            _ => None,
        }
    }

    /// Whether it allows CPU index `to`. `group_holds(group, to)`: whether the plan's group holds
    /// `to`, false for a group the plan does not have; `set_holds(set, to)`: whether the interned
    /// table's entry holds it ([`Bits::holds`]), false where there is no table.
    pub fn allows(
        self,
        to: u32,
        group_holds: impl FnOnce(u32, u32) -> bool,
        set_holds: impl FnOnce(u32, u32) -> bool,
    ) -> bool {
        match self {
            Hard::Pinned(cpu) => cpu == to,
            Hard::Group(group) => group_holds(group, to),
            Hard::Set(set) => set_holds(set, to),
            Hard::Any => true,
        }
    }

    /// Whether a thread with it may ever be moved: whether it can allow more than one processor.
    /// A group or a set of one is taken as more, which only marks the thread movable early (the
    /// flag says only that it may have moved; `origin_sync::threads`, "Movable").
    pub const fn may_move(self) -> bool {
        !matches!(self, Hard::Pinned(_))
    }
}

/// The interned sets' bitmaps: [`SETS`] entries of one bit per processor, read without a lock
/// (the module documentation, "The interned sets").
#[derive(Debug)]
pub struct Bits {
    /// 64-bit words per entry.
    words: usize,
    /// The machine's processors: CPU indexes `0..processors`.
    processors: u32,
    /// `SETS * words` words, entry by entry.
    cells: Vec<AtomicU64>,
}

impl Bits {
    /// Bitmaps for CPU indexes `0..processors`, all clear; `None` without the memory, or for no
    /// processor.
    pub fn new(processors: u32) -> Option<Bits> {
        if processors == 0 {
            return None;
        }
        let words = (processors as usize).div_ceil(64);
        let total = words.checked_mul(SETS)?;
        let mut cells = Vec::new();
        cells.try_reserve_exact(total).ok()?;
        cells.extend((0..total).map(|_| AtomicU64::new(0)));
        Some(Bits {
            words,
            processors,
            cells,
        })
    }

    /// Whether entry `set` holds CPU index `to`: false past the table or the machine.
    pub fn holds(&self, set: u32, to: u32) -> bool {
        if to >= self.processors {
            return false;
        }
        let (word, bit) = ((to / 64) as usize, to % 64);
        (set as usize)
            .checked_mul(self.words)
            .and_then(|start| self.cells.get(start + word))
            .is_some_and(|cell| cell.load(Relaxed) & (1 << bit) != 0)
    }

    /// The machine's processors, as it was made for.
    pub fn processors(&self) -> u32 {
        self.processors
    }

    /// Word `word` of the set `wanted` would make.
    fn wanted_word(wanted: &[u32], word: usize) -> u64 {
        wanted
            .iter()
            .filter(|&&cpu| cpu as usize / 64 == word)
            .fold(0, |bits, &cpu| bits | 1 << (cpu % 64))
    }

    /// Whether entry `set` is the set `wanted`.
    fn equals(&self, set: usize, wanted: &[u32]) -> bool {
        (0..self.words).all(|word| {
            self.cells
                .get(set * self.words + word)
                .is_some_and(|cell| cell.load(Relaxed) == Self::wanted_word(wanted, word))
        })
    }

    /// Writes the set `wanted` into entry `set`, which no thread holds.
    fn write(&self, set: usize, wanted: &[u32]) {
        for word in 0..self.words {
            if let Some(cell) = self.cells.get(set * self.words + word) {
                cell.store(Self::wanted_word(wanted, word), Relaxed);
            }
        }
    }
}

/// Why a set was not taken.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    /// It holds no processor (S11: an empty set is refused).
    Empty,
    /// It names a processor past the machine's.
    Wide,
    /// Every entry is held by another set (the module documentation).
    Full,
}

/// How many threads hold each entry. Behind the caller's lock: [`Counts::take`] and
/// [`Counts::release`] are its only writers of the bitmaps too.
#[derive(Debug)]
pub struct Counts([u32; SETS]);

impl Default for Counts {
    fn default() -> Self {
        Self::new()
    }
}

impl Counts {
    /// No entry held.
    pub const fn new() -> Self {
        Self([0; SETS])
    }

    /// One more hold of the set `wanted`, CPU indexes in any order and repeated freely: the entry
    /// that already is it, or a free one written to be it. Its index, or why not, with nothing
    /// changed.
    pub fn take(&mut self, bits: &Bits, wanted: &[u32]) -> Result<u32, Refused> {
        if wanted.is_empty() {
            return Err(Refused::Empty);
        }
        if wanted.iter().any(|&cpu| cpu >= bits.processors) {
            return Err(Refused::Wide);
        }
        let held = (0..SETS).find(|&set| self.0[set] != 0 && bits.equals(set, wanted));
        let set = match held {
            Some(set) => set,
            None => {
                let free = (0..SETS)
                    .find(|&set| self.0[set] == 0)
                    .ok_or(Refused::Full)?;
                bits.write(free, wanted);
                free
            }
        };
        let raised = self.0[set].checked_add(1).ok_or(Refused::Full)?;
        self.0[set] = raised;
        u32::try_from(set).map_err(|_| Refused::Full)
    }

    /// One hold of entry `set` given back. `false`, with nothing changed, for an entry no thread
    /// holds or one past the table.
    pub fn release(&mut self, set: u32) -> bool {
        let Some(count) = self.0.get_mut(set as usize) else {
            return false;
        };
        let Some(lowered) = count.checked_sub(1) else {
            return false;
        };
        *count = lowered;
        true
    }

    /// How many threads hold entry `set`.
    pub fn held(&self, set: u32) -> u32 {
        self.0.get(set as usize).copied().unwrap_or(0)
    }

    /// How many entries some thread holds.
    pub fn in_use(&self) -> usize {
        self.0.iter().filter(|&&count| count != 0).count()
    }
}

/// The processors an affinity change tries for a thread on `from`, nearest first (S11, the
/// coordinating session's ruling Q7): the members of `from`'s groups, narrowest first, each level's
/// new members ascending; then every CPU index below `count` that no group of `from`'s holds,
/// ascending. `from` itself is never given, and no processor twice. `levels` are `from`'s groups,
/// each ascending and each holding the narrower ones (`balance::Plan::levels`); with none, the
/// order is the indexes ascending.
pub fn nearest<'a>(
    from: u32,
    levels: &'a [&'a [u32]],
    count: u32,
) -> impl Iterator<Item = u32> + 'a {
    let in_level = move |k: usize, cpu: u32| {
        levels
            .get(k)
            .is_some_and(|group| group.binary_search(&cpu).is_ok())
    };
    let grouped = (0..levels.len()).flat_map(move |k| {
        levels
            .get(k)
            .copied()
            .unwrap_or(&[])
            .iter()
            .copied()
            .filter(move |&cpu| cpu != from && (k == 0 || !in_level(k - 1, cpu)))
    });
    let widest = levels.len().checked_sub(1);
    let rest =
        (0..count).filter(move |&cpu| cpu != from && !widest.is_some_and(|k| in_level(k, cpu)));
    grouped.chain(rest)
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec;

    const UNSET: u32 = u32::MAX;

    #[test]
    fn every_kind_packs_and_unpacks_at_its_bounds() {
        for hard in [
            Hard::Pinned(0),
            Hard::Pinned(MAX_PAYLOAD),
            Hard::Group(0),
            Hard::Group(MAX_PAYLOAD),
            Hard::Set(0),
            Hard::Set(SETS as u32 - 1),
            Hard::Any,
        ] {
            let packed = hard.pack().expect("a payload in range");
            assert_eq!(Hard::unpack(packed), Some(hard), "{hard:?}");
        }
        assert_eq!(Hard::Pinned(MAX_PAYLOAD + 1).pack(), None);
        assert_eq!(Hard::Group(u32::MAX).pack(), None);
        // A set past the table, and Any with a payload, mean nothing.
        assert_eq!(
            Hard::unpack(Hard::Set(SETS as u32).pack().unwrap_or(0)),
            None
        );
        assert_eq!(Hard::unpack(3 << KIND_SHIFT | 1), None);
        assert_eq!(
            Hard::unpack(UNSET),
            None,
            "origin_sync's HARD_UNSET allows nothing"
        );
        // The kinds are told apart.
        assert_ne!(Hard::Pinned(5).pack(), Hard::Group(5).pack());
        assert_ne!(Hard::Group(5).pack(), Hard::Set(5).pack());
    }

    #[test]
    fn each_kind_allows_what_it_names() {
        let bits = Bits::new(130).expect("bitmaps");
        let mut counts = Counts::new();
        let set = counts.take(&bits, &[1, 64, 129]).expect("a set");
        let groups: [&[u32]; 2] = [&[0, 1], &[2, 3, 4]];
        let in_set = |set: u32, to: u32| bits.holds(set, to);
        let holds = |group: u32, to: u32| {
            groups
                .get(group as usize)
                .is_some_and(|members| members.contains(&to))
        };
        for to in 0..130 {
            assert_eq!(Hard::Pinned(7).allows(to, holds, in_set), to == 7);
            assert_eq!(
                Hard::Group(1).allows(to, holds, in_set),
                (2..=4).contains(&to)
            );
            assert_eq!(
                Hard::Set(set).allows(to, holds, in_set),
                [1, 64, 129].contains(&to)
            );
            assert!(Hard::Any.allows(to, holds, in_set));
        }
        // A group the plan does not have, and a processor past the machine, allow nothing.
        assert!(!Hard::Group(9).allows(2, holds, in_set));
        assert!(!Hard::Set(set).allows(130, holds, in_set));
        assert!(
            !Hard::Set(set + 1).allows(1, holds, in_set),
            "an entry no thread holds is clear"
        );
        assert!(!Hard::Pinned(0).may_move());
        assert!(Hard::Set(set).may_move() && Hard::Group(0).may_move() && Hard::Any.may_move());
    }

    #[test]
    fn equal_sets_share_an_entry_and_different_ones_do_not() {
        let bits = Bits::new(8).expect("bitmaps");
        let mut counts = Counts::new();
        let a = counts.take(&bits, &[3, 1]).expect("a");
        let b = counts.take(&bits, &[1, 3, 1]).expect("the same set");
        let c = counts.take(&bits, &[1]).expect("another");
        assert_eq!(a, b);
        assert_ne!(a, c);
        assert_eq!(counts.held(a), 2);
        assert_eq!(counts.held(c), 1);
        assert_eq!(counts.in_use(), 2);
    }

    #[test]
    fn an_empty_set_and_one_past_the_machine_are_refused() {
        let bits = Bits::new(4).expect("bitmaps");
        let mut counts = Counts::new();
        assert_eq!(counts.take(&bits, &[]), Err(Refused::Empty));
        assert_eq!(counts.take(&bits, &[0, 4]), Err(Refused::Wide));
        assert_eq!(counts.in_use(), 0, "a refusal changes nothing");
        assert!(Bits::new(0).is_none());
    }

    #[test]
    fn a_full_table_refuses_and_an_entry_is_reused_only_after_its_last_hold() {
        let bits = Bits::new(64).expect("bitmaps");
        let mut counts = Counts::new();
        let taken: Vec<u32> = (0..SETS as u32)
            .map(|cpu| counts.take(&bits, &[cpu]).expect("a free entry"))
            .collect();
        assert_eq!(counts.in_use(), SETS);
        assert_eq!(counts.take(&bits, &[40, 41]), Err(Refused::Full));
        // An equal set still shares a held entry when the table is full.
        assert_eq!(counts.take(&bits, &[5]), Ok(taken[5]));
        // Entry 5 is held twice: one release leaves it held, and its bitmap as it was.
        assert!(counts.release(taken[5]));
        assert_eq!(counts.take(&bits, &[40, 41]), Err(Refused::Full));
        assert!(bits.holds(taken[5], 5));
        assert!(counts.release(taken[5]));
        let reused = counts.take(&bits, &[40, 41]).expect("the freed entry");
        assert_eq!(reused, taken[5]);
        assert!(bits.holds(reused, 40) && bits.holds(reused, 41) && !bits.holds(reused, 5));
        // Releasing what no thread holds is refused.
        let mut empty = Counts::new();
        assert!(!empty.release(0));
        assert!(!empty.release(SETS as u32));
    }

    #[test]
    fn the_nearest_member_comes_first_and_no_processor_twice() {
        // CPU 0's core, package and machine on an 8-processor tree.
        let core: &[u32] = &[0, 1];
        let package: &[u32] = &[0, 1, 2, 3];
        let machine: &[u32] = &[0, 1, 2, 3, 4, 5, 6, 7];
        let levels = [core, package, machine];
        assert_eq!(
            nearest(0, &levels, 8).collect::<Vec<_>>(),
            vec![1, 2, 3, 4, 5, 6, 7]
        );
        // CPU 5's levels: the lowest index among equals, the source never given.
        let core5: &[u32] = &[4, 5];
        let package5: &[u32] = &[4, 5, 6, 7];
        let levels5 = [core5, package5, machine];
        assert_eq!(
            nearest(5, &levels5, 8).collect::<Vec<_>>(),
            vec![4, 6, 7, 0, 1, 2, 3]
        );
        // With no levels, the indexes ascending; processors no group holds come last.
        assert_eq!(nearest(2, &[], 4).collect::<Vec<_>>(), vec![0, 1, 3]);
        assert_eq!(nearest(0, &[core], 4).collect::<Vec<_>>(), vec![1, 2, 3]);
    }
}
