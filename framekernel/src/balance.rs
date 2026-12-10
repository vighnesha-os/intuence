//! The balancer's plan (ADR-0020 S7, S8 and S10; TASKS item 98): for each processor, the groups it
//! searches, nearest first, with each group's move period and whether its processors share a
//! last-level cache; and the choice among the threads a pull may take.
//!
//! Pure: built once from the scheduling domains (`intuence_frame::domains`), no `unsafe`, tested on
//! the host. `sched`'s idle pull, idle kick and periodic pull read it.
//!
//! # Levels
//!
//! A processor's levels are the groups of the domains' tree that hold it, narrowest first (its
//! core, its caches, its die, its package, its node), and then the whole machine, unless the
//! widest of them already is the machine. An idle processor looks for a thread to pull at the
//! first level that has one (S7.1), and a crowded one looks for an idle processor the same way
//! (S7.2). So a thread leaves its node only when nothing nearer was found, which is S10's NUMA
//! rule for the idle pull.
//!
//! # Periods (S10)
//!
//! S10: "a thread moves at most once per period of the widest level the move crosses", one tick
//! at the core and cache levels, 4 at the package, 16 at the node and the machine. A move made at
//! a level, between two processors that level's one group holds, crosses every narrower level:
//! it leaves a core to stay in a cache, a cache to stay in a package, a package to stay in a
//! node, a node to stay in the machine. So each kind of level has the period of the move that
//! leaves it ([`crossing_period`]), and a level's period is the longest among the levels narrower
//! than it; the narrowest level's is one tick. On a tree in the usual order this is S10's table.
//!
//! It also holds on a tree in another order, which the kind of a level alone would not: the tree
//! is ordered by refinement, and QEMU's machines put two nodes inside one package and one cache,
//! so a move inside a node there leaves only a core (one tick), and a move that leaves the node
//! waits the node's 16, though it stays in the cache.
//!
//! A level of single processors is not in the tree, but leaving one is still crossed: where every
//! processor is a node, a package or a cache of its own, every move starts from that period.
//!
//! # Sharing the last-level cache (S10)
//!
//! Only a processor that shares the source's last-level cache may pull a cache-hot thread. Two
//! processors share it when one group of the tree's last-level-cache level holds both, so a
//! level shares it when it is that level or a narrower one.
//!
//! # Crossing a node (S7.3, S10)
//!
//! A level's step says whether a move made at it leaves a NUMA node, as its period says what the
//! move crosses: it does when a narrower level is a node level, or when every processor is a node
//! of its own. The periodic pull's threshold is half as large again at such a level
//! ([`worth_pulling`]).
//!
//! Where no processor reports a cache at all, the package stands in (the coordinating session's
//! ruling Q8 on TASKS item 98's contract): met only on an emulated AMD guest, whose software
//! processor reports no cache leaf. Where caches are reported and no level of the tree is the
//! last-level cache's, each processor has its own, and nobody shares.
#![forbid(unsafe_code)]

use alloc::vec::Vec;

use intuence_frame::domains::{Kind, Tree};
use intuence_frame::sync::balance::Load;

/// The cache-hot window H, in microseconds (ADR-0020 S10: "H starts at 1 ms", a hypothesis).
pub const HOT_MICROS: u64 = 1000;

/// The period of a move that leaves a group of the kind `kind`, in ticks of the thread's
/// processor (S10; the module documentation, "Periods"): leaving a core or an L2 for another in
/// the same cache is S10's "cache level", one tick; leaving a last-level cache or a die for
/// another in the same package is its "package", 4; leaving a package or a node is its "node" and
/// "machine", 16.
pub const fn crossing_period(kind: Kind) -> u64 {
    match kind {
        Kind::Core | Kind::Cluster => 1,
        Kind::LastCache | Kind::Die => 4,
        Kind::Package | Kind::Node => 16,
    }
}

/// One level of the domains' tree, as the plan reads it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shape {
    /// The kinds the level stands for, in [`Kind::ALL`]'s order.
    pub kinds: Vec<Kind>,
    /// Its groups, each the CPU indexes of its processors, ascending.
    pub groups: Vec<Vec<u32>>,
}

/// The tree's levels, narrowest first, as [`Shape`]s.
pub fn shapes(tree: &Tree) -> Vec<Shape> {
    tree.levels()
        .iter()
        .map(|level| Shape {
            kinds: Kind::ALL.into_iter().filter(|&k| level.is(k)).collect(),
            groups: level.groups(),
        })
        .collect()
}

/// One level of one processor's search.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Step {
    /// Which of the plan's groups: an index into [`Plan::groups`].
    pub group: usize,
    /// The move period of a move made at this level, in ticks.
    pub period: u64,
    /// Whether every processor of the group shares this processor's last-level cache.
    pub shares_cache: bool,
    /// Whether a move made at this level leaves a NUMA node (the module documentation, "Crossing
    /// a node").
    pub crosses_node: bool,
}

/// Where sharing the last-level cache is read from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CacheFrom {
    /// The tree's last-level-cache level.
    Reported,
    /// The package level: no processor reports a cache.
    Package,
    /// Nobody shares: caches are reported and each processor has its own, or no cache is reported
    /// and each package holds one processor.
    Nobody,
}

/// The plan: every group, once, and each processor's levels.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plan {
    /// Every group some processor searches, each the CPU indexes of its processors, ascending.
    pub groups: Vec<Vec<u32>>,
    /// For each CPU index, its levels, narrowest first; empty for an index the tree does not hold.
    pub near: Vec<Vec<Step>>,
    /// Where sharing the last-level cache is read from.
    pub cache_from: CacheFrom,
}

impl Plan {
    /// Builds the plan for CPU indexes `0..count` from the tree's levels `shapes`, narrowest
    /// first, and the processors it covers, `cpus`. `caches_reported`: whether any processor
    /// reports a cache (its own report, or a usable PPTT's). `nodes`: how many NUMA nodes hold a
    /// processor, 0 where the firmware places none.
    pub fn build(
        shapes: &[Shape],
        cpus: &[u32],
        count: usize,
        caches_reported: bool,
        nodes: usize,
    ) -> Plan {
        let has = |kind: Kind| shapes.iter().position(|shape| shape.kinds.contains(&kind));
        let (cache_level, cache_from) = match (has(Kind::LastCache), has(Kind::Package)) {
            (Some(level), _) => (Some(level), CacheFrom::Reported),
            (None, Some(level)) if !caches_reported => (Some(level), CacheFrom::Package),
            (None, _) => (None, CacheFrom::Nobody),
        };
        let mut groups: Vec<Vec<u32>> = Vec::new();
        let mut near: Vec<Vec<Step>> = (0..count).map(|_| Vec::new()).collect();
        // What every move crosses, though the tree has no level for it: a kind whose every group
        // is one processor. A cache of its own for each (caches reported, and no level for the
        // last one), a package of its own, a node of its own.
        let many = cpus.len() > 1;
        let mut period = 1;
        if many && caches_reported && has(Kind::LastCache).is_none() {
            period = period.max(crossing_period(Kind::LastCache));
        }
        if many && has(Kind::Package).is_none() {
            period = period.max(crossing_period(Kind::Package));
        }
        if many && nodes == cpus.len() {
            period = period.max(crossing_period(Kind::Node));
        }
        // Each processor a node of its own: every move leaves one. Otherwise a move leaves a node
        // once a narrower level is a node level.
        let mut crosses_node = many && nodes > 1 && nodes == cpus.len();
        for (level, shape) in shapes.iter().enumerate() {
            // A move made at this level crosses every narrower one; the next level's moves cross
            // this one too.
            let step_period = period;
            let leaving = shape.kinds.iter().map(|&kind| crossing_period(kind)).max();
            period = period.max(leaving.unwrap_or(1));
            let period = step_period;
            let step_crosses = crosses_node;
            crosses_node |= nodes > 1 && shape.kinds.contains(&Kind::Node);
            let shares_cache = cache_level.is_some_and(|cache| level <= cache);
            for members in &shape.groups {
                let group = groups.len();
                groups.push(members.clone());
                for &cpu in members {
                    if let Some(steps) = near.get_mut(cpu as usize) {
                        steps.push(Step {
                            group,
                            period,
                            shares_cache,
                            crosses_node: step_crosses,
                        });
                    }
                }
            }
        }
        // The machine, unless the widest level already holds every processor in one group.
        let whole = shapes
            .last()
            .is_some_and(|shape| shape.groups.len() == 1 && shape.groups[0].len() == cpus.len());
        if !whole && cpus.len() > 1 {
            let mut all = cpus.to_vec();
            all.sort_unstable();
            let group = groups.len();
            groups.push(all);
            for &cpu in cpus {
                if let Some(steps) = near.get_mut(cpu as usize) {
                    steps.push(Step {
                        group,
                        period,
                        shares_cache: false,
                        crosses_node,
                    });
                }
            }
        }
        Plan {
            groups,
            near,
            cache_from,
        }
    }

    /// Processor `cpu`'s step at its level `level`.
    pub fn step(&self, cpu: usize, level: usize) -> Option<Step> {
        self.near.get(cpu)?.get(level).copied()
    }

    /// Processor `cpu`'s groups, narrowest first: what `intuence_sync::balance`'s searches take.
    pub fn levels(&self, cpu: usize) -> Vec<&[u32]> {
        self.near
            .get(cpu)
            .map(|steps| {
                steps
                    .iter()
                    .filter_map(|step| self.groups.get(step.group).map(Vec::as_slice))
                    .collect()
            })
            .unwrap_or_default()
    }
}

/// A thread a pull may take: its slot in the source's queue, its pass there, and whether the
/// source last judged it not cache-hot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Candidate {
    pub slot: usize,
    pub pass: u64,
    pub cold: bool,
}

/// Of `candidates`, the thread a pull takes (S7.1: "preferring threads that are not cache-hot"):
/// one that is not cache-hot before one that is, then the lowest pass, which has waited longest
/// for its share, then the lowest slot. A cache-hot thread only if `hot_allowed`: the puller
/// shares the source's last-level cache (S10).
pub fn pick(candidates: impl Iterator<Item = Candidate>, hot_allowed: bool) -> Option<Candidate> {
    candidates
        .filter(|candidate| candidate.cold || hot_allowed)
        .min_by_key(|candidate| (!candidate.cold, candidate.pass, candidate.slot))
}

/// A queue's load as it is published (S9): its runnable contexts' weights, times 1024 over the
/// processor's capacity, so a slower processor counts as more loaded for the same threads. A
/// capacity of 0 is read as 1: such a processor is the most loaded there is.
pub fn scaled(weight: u32, capacity: u16) -> u32 {
    let scaled = u64::from(weight) * 1024 / u64::from(capacity.max(1));
    u32::try_from(scaled).unwrap_or(u32::MAX)
}

/// Whether the periodic pull should take a thread whose weight, scaled by the puller's capacity,
/// is `weight`, from a processor whose load is `theirs` to one whose load is `mine` (ADR-0020
/// S7.3): if moving it lowers the larger of the two loads, that is, if the difference exceeds the
/// thread's weight, and at a level whose moves leave a node (`crosses_node`) one and a half times
/// it.
///
/// After the move the larger load is the greater of `theirs` less the thread's weight there and
/// `mine` plus its weight here. Both are below `theirs` exactly when `mine` plus its weight here
/// is, which is the difference exceeding `weight`. An even pair, or one uneven by exactly one
/// thread, is left as it is: a move would only swap which processor is the heavier.
pub fn worth_pulling(mine: u32, theirs: u32, weight: u32, crosses_node: bool) -> bool {
    let Some(difference) = theirs.checked_sub(mine) else {
        return false;
    };
    let threshold = if crosses_node {
        u64::from(weight) * 3 / 2
    } else {
        u64::from(weight)
    };
    u64::from(difference) > threshold
}

/// Whether a level whose period is `period` ticks is looked at by the periodic pull at the
/// processor's tick `tick` (ADR-0020 S7.3: "on that level's period"). S10's periods, 1, 4 and
/// 16, each divide the next, so a level that is due has every narrower level due too.
pub const fn due(tick: u64, period: u64) -> bool {
    period != 0 && tick.is_multiple_of(period)
}

/// The periodic pull's pass-over (ADR-0020 S7.3's note on TASKS item 203; the coordinating
/// session's ruling Q1 on its finding): the source a busy processor's last look moved nothing
/// from, with the level it was found at, which that level's next look passes over. Any look that
/// moved nothing sets it, whatever the reason: nothing to take under the locks, a lock held at its
/// one try, a move refused or to be tried later, no room, moves withdrawn.
///
/// It is there for a published word that stays wrong for a whole period: a queue whose flow
/// yields publishes nothing at the yield, so after a tick that left a thread judged cold and a
/// yield that runs it, its word says "a cold thread waits" until its next tick. A looker whose tick
/// sits at a fixed point of that source's period, as the spread ticks put it, reads the word the
/// same way at each of its looks at that level. With `busiest`'s fixed tie, the same source would
/// then win every look and give nothing, and another as heavy beside it would never be looked at.
/// Passed over, the next look at that level goes to the busiest other source worth a look there,
/// or, if none is, to a wider due level or to none. So after a look that moved nothing, the next
/// look at that level may compare with a source that is not the busiest: the departure from S7.3's
/// words that the note names. A move still has to lower the larger of the two loads, and a tick
/// still makes at most one look and one move.
///
/// The word itself stays wrong, and the pass-over bounds what it costs only where one source's
/// word stays wrong: to every other look at its level. It is one word for every level, so a second
/// source whose word stays wrong at a narrower level can still keep a wider level from being
/// looked at: the pass-over then alternates with period 2 against that level's even period. Two
/// stale sources at one level alternate, and a third there is never looked at. These are limits
/// (TASKS item 203's review, R1; TASKS item 208 weighs a word for each level).
///
/// One word, written only by its own processor at its own ticks; 0 is nothing passed over.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PassOver(u64);

impl PassOver {
    /// Nothing passed over.
    pub const NONE: Self = Self(0);

    /// What a look at processor `cpu`, found at `level` of the looker's plan, sets when it moves
    /// nothing: nothing if the level does not fit the word, which no plan's levels come near.
    pub fn of(cpu: u32, level: usize) -> Self {
        u32::try_from(level)
            .ok()
            .and_then(|level| level.checked_add(1))
            .map_or(Self::NONE, |level| {
                Self((u64::from(level) << 32) | u64::from(cpu))
            })
    }

    /// The pass-over its processor keeps as `word`.
    pub const fn from_word(word: u64) -> Self {
        Self(word)
    }

    /// As its processor keeps it.
    pub const fn word(self) -> u64 {
        self.0
    }

    /// The level it was set at, if anything is passed over.
    fn level(self) -> Option<usize> {
        (self.0 >> 32)
            .checked_sub(1)
            .and_then(|level| usize::try_from(level).ok())
    }

    /// Whether a look at `level` passes over processor `cpu`.
    pub fn refuses(self, cpu: u32, level: usize) -> bool {
        self.level() == Some(level) && self.0 & u64::from(u32::MAX) == u64::from(cpu)
    }

    /// What is passed over after a tick whose due levels `due` marks, and whose look, if it made
    /// one, was at `look`'s processor and level and moved a thread or not:
    /// - after a move, nothing, so its source may be looked at again;
    /// - after a look that moved nothing, that look's source at its level;
    /// - with no look, nothing once its level was due (that level's look was made without it),
    ///   and itself while its level was not.
    pub fn after(self, due: impl Fn(usize) -> bool, look: Option<(u32, usize, bool)>) -> Self {
        match look {
            Some((_, _, true)) => Self::NONE,
            Some((cpu, level, false)) => Self::of(cpu, level),
            None if self.level().is_some_and(&due) => Self::NONE,
            None => self,
        }
    }

    /// Whether the tick's look `look` ([`PassOver::after`]'s) replaced this pass-over: one is set,
    /// and that look, at another level, moved nothing, so the pass-over becomes its. That is the
    /// mechanism of TASKS item 203's review's R1, counted for TASKS item 208 (and its review's
    /// R208-4): a source whose word stays wrong at a narrower level can so keep a wider level from
    /// being looked at, whether or not the wider level was due at that tick. A look at the
    /// pass-over's own level is its level's next look, and a move ends it: neither is counted.
    pub fn replaced_by(self, look: Option<(u32, usize, bool)>) -> bool {
        matches!(look, Some((_, level, false)) if self.level().is_some_and(|set| set != level))
    }
}

/// Whether a periodic look that took nothing was drawn by a word gone stale (TASKS item 208): the
/// source's published word `word`, as it stood under the source's lock, passes S7.3's rule
/// before the locks ([`Load::has_surplus`] and [`worth_a_look`]), and the word it would publish
/// now, `now`, does not, both weighed against the puller's own load `mine` and `capacity` as the
/// look found them, at a level that crosses a node or not. A look the word drew rightly, which
/// took nothing for a reason the word cannot show (a thread moved too recently, pinned, outside
/// its affinity, unpublished), is not counted.
pub fn periodic_stale(word: Load, now: Load, mine: u32, capacity: u16, crosses_node: bool) -> bool {
    let draws = |load: Load| load.has_surplus() && worth_a_look(mine, load, capacity, crosses_node);
    draws(word) && !draws(now)
}

/// Whether an idle look that took nothing was drawn by a word gone stale (TASKS item 208): the
/// source's published word `word`, as it stood under the source's lock, shows a surplus, which is
/// what draws an idle pull's look to a crowded processor ([`Load::has_surplus`]), and its census
/// now, `now`, does not.
pub fn idle_stale(word: Load, now: Load) -> bool {
    word.has_surplus() && !now.has_surplus()
}

/// What a queue publishes of its waiting threads (`intuence_sync::balance::Load`), from the slots
/// that wait (`waiting`, a bit a slot), those its processor judged not cache-hot (`cold`, as
/// `RunQueue::cold` gives them) and each slot's weight: the lightest weight among the waiting
/// threads judged cold, 0 when none is, and whether one is, `cold & waiting != 0` (the
/// coordinating session's ruling R99-2 on TASKS item 99's review). Only those may a periodic pull
/// take, and the lightest of them is the one a move needs the smallest difference for, so a light
/// thread that is hot does not draw looks that take nothing (the delta review's D8). A slot
/// judged cold that does not wait counts for neither.
pub fn waiting_summary(waiting: u16, cold: u16, weight: impl Fn(usize) -> u32) -> (u32, bool) {
    let mut left = waiting & cold;
    let mut lightest = 0u32;
    while left != 0 {
        let slot = left.trailing_zeros() as usize;
        left &= left - 1;
        let w = weight(slot);
        lightest = if lightest == 0 { w } else { lightest.min(w) };
    }
    (lightest, cold & waiting != 0)
}

/// "Each held two"'s conditions (the boot proof "load balancing"; TASKS item 99, the coordinating
/// session's rulings R99-2 on its review and D1 on the delta review), kept here as a function of
/// the counts so that the host tests them. `held` is how many of the case's threads each
/// processor that takes part holds, `boot` the boot processor's place in it, if it takes part,
/// and `spawned` how many threads the case started.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HeldTwo {
    /// Every thread counted, and every processor within one of their mean.
    pub within: bool,
    /// No two processors other than the boot processor more than one apart.
    pub close: bool,
    /// The boot processor, its boot flow counted, no more than one above the most any other
    /// processor holds: never inside the boot processor's short window for its last case thread
    /// (R98-1's shape), since with at least N + 2 threads on N processors another one holds two
    /// whenever it does.
    pub bounded: bool,
    /// The most any processor other than the boot processor holds, for the line.
    pub others_most: usize,
}

impl HeldTwo {
    /// Whether all three conditions hold.
    pub const fn holds(self) -> bool {
        self.within && self.close && self.bounded
    }
}

/// The three conditions of "each held two" on `held` ([`HeldTwo`]). Neither of the first two
/// counts the boot flow; the bound counts it as one more on the boot processor.
pub fn held_two(held: &[usize], boot: Option<usize>, spawned: usize) -> HeldTwo {
    let count = held.len();
    let within = count != 0
        && held.iter().sum::<usize>() == spawned
        && held
            .iter()
            .all(|&n| count * n + count >= spawned && count * n <= spawned + count);
    let others = held
        .iter()
        .enumerate()
        .filter(|&(at, _)| Some(at) != boot)
        .map(|(_, &n)| n);
    let (lo, hi) = others.fold((usize::MAX, 0), |(lo, hi), n| (lo.min(n), hi.max(n)));
    let close = hi.saturating_sub(lo) <= 1;
    let on_boot = boot.and_then(|at| held.get(at)).copied();
    // Its boot flow counted, the boot processor's n + 1 against the others' most plus one: n at
    // most the others' most. With no other processor, nothing to bound.
    let bounded = on_boot.is_none_or(|n| lo == usize::MAX || n <= hi);
    HeldTwo {
        within,
        close,
        bounded,
        others_most: hi,
    }
}

/// The periodic pull's rule on a source's published word, before any lock (ADR-0020 S7.3 and
/// S10; the coordinating session's rulings (c) on the round's stop and R99-2 on the review):
/// worth a look only if a waiting thread there was judged cold, since the periodic pull takes no
/// other, and if a move of its lightest waiting thread, scaled by the puller's `capacity`, would
/// lower the larger of the two loads ([`worth_pulling`]). `mine` is the puller's own load. The
/// rule is applied again under both locks, with the thread the look would take.
pub fn worth_a_look(mine: u32, theirs: Load, capacity: u16, crosses_node: bool) -> bool {
    theirs.cold
        && worth_pulling(
            mine,
            theirs.load,
            scaled(u32::from(theirs.lightest), capacity),
            crosses_node,
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shape(kinds: &[Kind], groups: &[&[u32]]) -> Shape {
        Shape {
            kinds: kinds.to_vec(),
            groups: groups.iter().map(|g| g.to_vec()).collect(),
        }
    }

    fn all(n: u32) -> Vec<u32> {
        (0..n).collect()
    }

    /// The SMT machine of `boot-domains`: `core, L2 4x2; node 2x4; last-level cache, package 1x8`.
    #[test]
    fn the_smt_machine_s_levels_periods_and_cache() {
        let shapes = [
            shape(
                &[Kind::Core, Kind::Cluster],
                &[&[0, 1], &[2, 3], &[4, 5], &[6, 7]],
            ),
            shape(&[Kind::Node], &[&[0, 1, 2, 3], &[4, 5, 6, 7]]),
            shape(
                &[Kind::LastCache, Kind::Package],
                &[&[0, 1, 2, 3, 4, 5, 6, 7]],
            ),
        ];
        let plan = Plan::build(&shapes, &all(8), 8, true, 2);
        assert_eq!(plan.cache_from, CacheFrom::Reported);
        // Processor 5: its core, its node, the cache that is the machine. No machine level is
        // added: the widest level holds every processor already.
        let levels = plan.levels(5);
        assert_eq!(
            levels,
            [&[4u32, 5][..], &[4, 5, 6, 7], &[0, 1, 2, 3, 4, 5, 6, 7]]
        );
        let steps: Vec<(u64, bool)> = (0..3)
            .map(|level| plan.step(5, level).unwrap())
            .map(|step| (step.period, step.shares_cache))
            .collect();
        // A node inside one last-level cache shares it. A move between a core's two threads, or
        // inside a node, leaves at most a core: one tick. A move that leaves the node waits 16,
        // though it stays in the cache.
        assert_eq!(steps, [(1, true), (1, true), (16, true)]);
        assert_eq!(plan.step(5, 3), None);
        assert_eq!(plan.groups.len(), 7);
    }

    /// The two-package machine: `last-level cache, package, node 2x4`, then the machine.
    #[test]
    fn two_packages_share_no_cache_and_the_machine_is_added() {
        let shapes = [shape(
            &[Kind::LastCache, Kind::Package, Kind::Node],
            &[&[0, 1, 2, 3], &[4, 5, 6, 7]],
        )];
        let plan = Plan::build(&shapes, &all(8), 8, true, 2);
        assert_eq!(
            plan.levels(6),
            [&[4u32, 5, 6, 7][..], &[0, 1, 2, 3, 4, 5, 6, 7]]
        );
        // Inside the package, cache and node: one tick. Leaving all three at once: the longest.
        assert_eq!(
            plan.step(6, 0),
            Some(Step {
                group: 1,
                period: 1,
                shares_cache: true,
                crosses_node: false,
            })
        );
        assert_eq!(
            plan.step(6, 1),
            Some(Step {
                group: 2,
                period: 16,
                shares_cache: false,
                crosses_node: true,
            })
        );
    }

    /// No processor reports a cache (an emulated AMD guest): the package stands in.
    #[test]
    fn with_no_cache_reported_the_package_stands_in() {
        let shapes = [
            shape(&[Kind::Node], &[&[0, 1], &[2, 3]]),
            shape(&[Kind::Package], &[&[0, 1, 2, 3]]),
        ];
        let periods = |plan: &Plan| -> Vec<(u64, bool)> {
            (0..2)
                .map(|l| plan.step(0, l).unwrap())
                .map(|s| (s.period, s.shares_cache))
                .collect()
        };
        let plan = Plan::build(&shapes, &all(4), 4, false, 2);
        assert_eq!(plan.cache_from, CacheFrom::Package);
        assert_eq!(periods(&plan), [(1, true), (16, true)]);
        // With caches reported and no last-level-cache level, each processor has its own: nobody
        // shares, and every move leaves a cache.
        let plan = Plan::build(&shapes, &all(4), 4, true, 2);
        assert_eq!(plan.cache_from, CacheFrom::Nobody);
        assert_eq!(periods(&plan), [(4, false), (16, false)]);
    }

    /// A flat machine whose tree has no level at all (every package one processor, no SRAT), a
    /// tree that does not hold an index, and one processor.
    #[test]
    fn a_flat_machine_has_only_the_machine_level() {
        let plan = Plan::build(&[], &[0, 1, 3], 4, false, 0);
        assert_eq!(plan.cache_from, CacheFrom::Nobody);
        assert_eq!(plan.levels(1), [&[0u32, 1, 3][..]]);
        // Every processor is a package of its own, so every move leaves one.
        assert_eq!(
            plan.step(3, 0),
            Some(Step {
                group: 0,
                period: 16,
                shares_cache: false,
                crosses_node: false,
            })
        );
        // Index 2 did not start: it searches nothing, and nobody's level names it.
        assert!(plan.levels(2).is_empty());
        assert!(plan.levels(9).is_empty());
        // One processor has nobody to balance with.
        let plan = Plan::build(&[], &[0], 1, false, 0);
        assert!(plan.levels(0).is_empty() && plan.groups.is_empty());
    }

    /// QEMU's two-processor machine: one package and one cache, each processor a node of its
    /// own. The tree has no node level, and every move still leaves a node.
    #[test]
    fn a_level_of_single_processors_is_still_crossed() {
        let shapes = [shape(&[Kind::LastCache, Kind::Package], &[&[0, 1]])];
        let step = |nodes| Plan::build(&shapes, &all(2), 2, true, nodes).step(1, 0);
        assert_eq!(
            step(2),
            Some(Step {
                group: 0,
                period: 16,
                shares_cache: true,
                crosses_node: true,
            })
        );
        // With one node, or none placed, the move leaves only a core.
        assert_eq!(step(1).map(|s| s.period), Some(1));
        assert_eq!(step(0).map(|s| s.period), Some(1));
    }

    /// On a tree in the usual order, the periods are S10's table: one tick at the core and cache
    /// levels, 4 at the package, 16 at the node and the machine.
    #[test]
    fn periods_follow_s10_on_a_tree_in_the_usual_order() {
        let cpus = all(16);
        let halves = |size: u32| -> Vec<Vec<u32>> {
            (0..16 / size)
                .map(|g| (g * size..(g + 1) * size).collect())
                .collect()
        };
        let level = |kind, size| Shape {
            kinds: vec![kind],
            groups: halves(size),
        };
        let shapes = [
            level(Kind::Core, 2),
            level(Kind::LastCache, 4),
            level(Kind::Package, 8),
            level(Kind::Node, 8),
        ];
        // Two packages, each a node: the tree would merge them; kept apart here, one above the
        // other, the periods are the same.
        let plan = Plan::build(&shapes, &cpus, 16, true, 2);
        let periods: Vec<u64> = (0..5).map(|l| plan.step(0, l).unwrap().period).collect();
        assert_eq!(periods, [1, 1, 4, 16, 16]);
        let shares: Vec<bool> = (0..5)
            .map(|l| plan.step(0, l).unwrap().shares_cache)
            .collect();
        assert_eq!(shares, [true, true, false, false, false]);
    }

    /// S7.1 and S10: not cache-hot first, then the lowest pass; a cache-hot thread only for a
    /// puller that shares the cache.
    #[test]
    fn a_pull_prefers_a_thread_that_is_not_cache_hot_and_then_the_lowest_pass() {
        let c = |slot, pass, cold| Candidate { slot, pass, cold };
        let some = [
            c(3, 50, false),
            c(5, 90, true),
            c(7, 70, true),
            c(2, 70, true),
        ];
        assert_eq!(pick(some.into_iter(), true), Some(c(2, 70, true)));
        assert_eq!(pick(some.into_iter(), false), Some(c(2, 70, true)));
        // Only cache-hot threads: taken by a sharer, the lowest pass first, and by nobody else.
        let hot = [c(4, 80, false), c(1, 20, false), c(6, 20, false)];
        assert_eq!(pick(hot.into_iter(), true), Some(c(1, 20, false)));
        assert_eq!(pick(hot.into_iter(), false), None);
        assert_eq!(pick(core::iter::empty(), true), None);
    }

    /// S7.3 and S10: a move made at a level leaves a node once a narrower level is a node level,
    /// or when every processor is a node of its own; on a machine of one node, or none placed,
    /// never.
    #[test]
    fn a_step_crosses_a_node_only_above_a_node_level() {
        let crossing = |plan: &Plan, cpu: usize, levels: usize| -> Vec<bool> {
            (0..levels)
                .map(|l| plan.step(cpu, l).unwrap().crosses_node)
                .collect()
        };
        // The SMT machine: core, node, then the cache that is the machine.
        let smt = [
            shape(
                &[Kind::Core, Kind::Cluster],
                &[&[0, 1], &[2, 3], &[4, 5], &[6, 7]],
            ),
            shape(&[Kind::Node], &[&[0, 1, 2, 3], &[4, 5, 6, 7]]),
            shape(
                &[Kind::LastCache, Kind::Package],
                &[&[0, 1, 2, 3, 4, 5, 6, 7]],
            ),
        ];
        let plan = Plan::build(&smt, &all(8), 8, true, 2);
        assert_eq!(crossing(&plan, 5, 3), [false, false, true]);
        // The two-package machine: each package a node, then the machine added.
        let packages = [shape(
            &[Kind::LastCache, Kind::Package, Kind::Node],
            &[&[0, 1, 2, 3], &[4, 5, 6, 7]],
        )];
        let plan = Plan::build(&packages, &all(8), 8, true, 2);
        assert_eq!(crossing(&plan, 6, 2), [false, true]);
        // Two processors, each a node of its own: the one level is crossed.
        let pair = [shape(&[Kind::LastCache, Kind::Package], &[&[0, 1]])];
        assert_eq!(
            crossing(&Plan::build(&pair, &all(2), 2, true, 2), 1, 1),
            [true]
        );
        assert_eq!(
            crossing(&Plan::build(&pair, &all(2), 2, true, 1), 1, 1),
            [false]
        );
        assert_eq!(
            crossing(&Plan::build(&pair, &all(2), 2, true, 0), 1, 1),
            [false]
        );
        // A node level of one node (every processor in it) and a flat machine with no SRAT.
        let one = [
            shape(&[Kind::Core], &[&[0, 1], &[2, 3]]),
            shape(&[Kind::Node, Kind::Package], &[&[0, 1, 2, 3]]),
        ];
        assert_eq!(
            crossing(&Plan::build(&one, &all(4), 4, true, 1), 0, 2),
            [false, false]
        );
        assert_eq!(
            crossing(&Plan::build(&[], &[0, 1, 3], 4, false, 0), 3, 1),
            [false]
        );
    }

    /// S7.3: a pull only if the move lowers the larger of the two loads, past one and a half
    /// times the thread's weight at a level that leaves a node.
    #[test]
    fn a_periodic_pull_needs_more_than_the_thread_s_weight_and_half_again_across_a_node() {
        let w = scaled(8, 1024);
        // Three threads against one: a difference of two weights, worth a move at any level.
        assert!(worth_pulling(w, 3 * w, w, false));
        assert!(worth_pulling(w, 3 * w, w, true));
        // Two against one: a difference of one weight is not, at any level (a move would only
        // swap which is the heavier).
        assert!(!worth_pulling(w, 2 * w, w, false));
        assert!(!worth_pulling(w, 2 * w, w, true));
        // One more than the weight: worth it inside a node, not across one.
        assert!(worth_pulling(0, w + 1, w, false));
        assert!(!worth_pulling(0, w + 1, w, true));
        // Across a node, the edge is one and a half times it.
        assert!(!worth_pulling(0, w * 3 / 2, w, true));
        assert!(worth_pulling(0, w * 3 / 2 + 1, w, true));
        // An odd weight rounds its half down: 5 × 3 / 2 is 7, so 8 is past it.
        assert!(!worth_pulling(0, 7, 5, true));
        assert!(worth_pulling(0, 8, 5, true));
        // Never from a lighter or an equal processor, and nothing wraps.
        assert!(!worth_pulling(3 * w, w, w, false));
        assert!(!worth_pulling(w, w, 0, false));
        assert!(worth_pulling(0, u32::MAX, u32::MAX - 1, false));
        assert!(!worth_pulling(0, u32::MAX, u32::MAX, false));
        // Scaled by capacity: the same thread is heavier on a slower puller.
        assert!(worth_pulling(16, 30, scaled(8, 1024), false));
        assert!(!worth_pulling(16, 30, scaled(8, 512), false));
    }

    /// R99-2 and the delta review's D8: a queue publishes whether a waiting thread was judged
    /// cold, and the lightest weight among those, the only ones a periodic pull may take.
    #[test]
    fn a_queue_publishes_its_lightest_cold_waiting_weight_and_whether_one_waits() {
        let weights = [8, 21, 4, 17, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8];
        let weight = |slot: usize| weights[slot];
        // Nothing waits: no weight, and a slot judged cold that does not wait says nothing.
        assert_eq!(waiting_summary(0, 0b1110, weight), (0, false));
        // Slots 1 and 3 wait and neither was judged cold: nothing a periodic pull may take.
        assert_eq!(waiting_summary(0b1010, 0b0100, weight), (0, false));
        // Slot 3 waits and is cold: its weight, 17, though slot 1 waits too and is lighter.
        assert_eq!(waiting_summary(0b1010, 0b1100, weight), (17, true));
        // Slots 1 to 3 wait, slots 2 and 3 cold: the lighter of those two, 4.
        assert_eq!(waiting_summary(0b1110, 0b1100, weight), (4, true));
        // A light thread that is hot does not lower the weight: slot 2 waits hot beside cold 3.
        assert_eq!(waiting_summary(0b1100, 0b1000, weight), (17, true));
    }

    /// R99-2: the pre-lock rule looks at a source only if a waiting thread there was judged cold,
    /// and then by S7.3's rule on its lightest one.
    #[test]
    fn the_periodic_pull_skips_a_source_with_no_waiting_thread_judged_cold() {
        let load = |load, lightest, cold| Load {
            runnable: 3,
            waiting: 2,
            load,
            lightest,
            cold,
        };
        // Three threads against one: worth a look with a cold thread, and not without one.
        assert!(worth_a_look(8, load(24, 8, true), 1024, false));
        assert!(!worth_a_look(8, load(24, 8, false), 1024, false));
        // With a cold thread, still S7.3's rule: one weight more is not worth it, and across a
        // node one and a half is not either.
        assert!(!worth_a_look(8, load(16, 8, true), 1024, false));
        assert!(!worth_a_look(0, load(12, 8, true), 1024, true));
        assert!(worth_a_look(0, load(13, 8, true), 1024, true));
        // The weight is scaled by the puller's capacity.
        assert!(!worth_a_look(16, load(30, 8, true), 512, false));
    }

    /// "Each held two"'s conditions (R99-2 and D1): the shapes a correct kernel rests in pass,
    /// with the boot processor first and its boot flow written "bf" beside its count, and the
    /// shapes the periodic pull's faults leave are refused.
    #[test]
    fn each_held_two_passes_the_resting_shapes_and_refuses_the_faults() {
        let holds = |held: &[usize]| held_two(held, Some(0), held.iter().sum()).holds();
        // Two processors at [bf+2, 2] and [bf+1, 2]; three at [bf+2, 2, 1].
        assert!(holds(&[2, 2]));
        assert!(holds(&[1, 2]));
        assert!(holds(&[2, 2, 1]));
        // A spread of 78 threads on 65 processors, the boot processor at bf+2: 12 others at 2.
        let mut spread = alloc::vec![1usize; 65];
        spread[0] = 2;
        for n in spread.iter_mut().skip(1).take(12) {
            *n = 2;
        }
        assert_eq!(spread.iter().sum::<usize>(), 78);
        assert!(holds(&spread));
        // Refused: [bf+3, 1] on two processors, which is within one of the mean (the periodic
        // pull disabled, C99-1), by the bound alone.
        let left = held_two(&[3, 1], Some(0), 4);
        assert!(left.within && left.close && !left.bounded);
        // Refused: the stall the cold bit ends (C99-6), by the others' spread, 3 against 1.
        let stall = held_two(&[2, 3, 3, 3, 2, 1, 1, 1], Some(0), 16);
        assert!(stall.within && !stall.close && stall.bounded);
        // Refused: the boot processor at bf+3 and every other at 1.
        let mut hoard = alloc::vec![1usize; 65];
        hoard[0] = 3;
        assert!(!held_two(&hoard, Some(0), hoard.iter().sum()).holds());
        assert!(!held_two(&hoard, Some(0), hoard.iter().sum()).bounded);
        // Every thread must be counted; without the boot processor, only the others' spread.
        assert!(!held_two(&[2, 2], Some(0), 5).within);
        assert!(held_two(&[2, 2], None, 4).holds());
        assert_eq!(held_two(&[2, 3, 1], Some(0), 6).others_most, 3);
    }

    /// S7.3 and S10: a level is looked at on its period; S10's periods divide each other, so a
    /// due level has every narrower one due.
    #[test]
    fn a_level_is_due_on_its_period_and_its_narrower_levels_with_it() {
        let ticks: Vec<u64> = (1..=32).filter(|&t| due(t, 16)).collect();
        assert_eq!(ticks, [16, 32]);
        assert_eq!((1..=8).filter(|&t| due(t, 4)).count(), 2);
        assert!((1..=8).all(|t| due(t, 1)));
        assert!(!due(5, 0), "a period of 0 is never due");
        for tick in 0..64 {
            if due(tick, 16) {
                assert!(due(tick, 4) && due(tick, 1));
            }
            if due(tick, 4) {
                assert!(due(tick, 1));
            }
        }
    }

    /// TASKS item 203: a look that moved nothing passes its source over at that level's next look
    /// only; a move, or that level's look made without it, ends it, so the source is looked at
    /// again.
    #[test]
    fn a_look_that_moved_nothing_passes_its_source_over_at_that_levels_next_look() {
        // Level 1 is the node, due every 16 ticks; level 0 the core, due every tick.
        let node = |level: usize| level <= 1;
        let core = |level: usize| level == 0;
        // Processor 4's look across the node at processor 0 moved nothing.
        let passed = PassOver::NONE.after(node, Some((0, 1, false)));
        assert_eq!(passed, PassOver::of(0, 1));
        assert!(passed.refuses(0, 1));
        assert!(!passed.refuses(0, 0) && !passed.refuses(3, 1) && !passed.refuses(1, 1));
        // The ticks at which only the core is due, with no look: kept.
        let passed = passed.after(core, None);
        assert!(passed.refuses(0, 1));
        // The node's next look: processor 0 passed over, processor 3 looked at, and a thread
        // moved. Nothing is passed over, so processor 0 may be looked at again.
        let moved = passed.after(node, Some((3, 1, true)));
        assert_eq!(moved, PassOver::NONE);
        assert!(!moved.refuses(0, 1));
        // Had that look moved nothing, its own source would be passed over next.
        assert_eq!(passed.after(node, Some((3, 1, false))), PassOver::of(3, 1));
        // With no other source worth a look, that level's due tick ends it too.
        assert_eq!(passed.after(node, None), PassOver::NONE);
        // The word round-trips, and nothing passed over refuses nothing.
        assert_eq!(PassOver::from_word(passed.word()), passed);
        assert!(!PassOver::NONE.refuses(0, 0));
        assert_eq!(PassOver::default(), PassOver::NONE);
        assert_eq!(PassOver::NONE.after(node, None), PassOver::NONE);
        // A level whose mark would not fit the word is nothing passed over (the review's R7).
        let widest = u32::MAX as usize;
        assert_eq!(PassOver::of(3, widest), PassOver::NONE);
        assert!(PassOver::of(3, widest - 1).refuses(3, widest - 1));
    }

    /// TASKS item 203's limit (its review's R1): the pass-over is one word for every level, so a
    /// second source whose word stays wrong at a narrower level makes it alternate with period 2,
    /// and against the wider level's even period the same parity comes at each of that level's
    /// looks: here processor 6, whose word stays wrong too, wins every look at the node, and
    /// processor 7, beside it and worth a look, is never looked at.
    #[test]
    fn a_second_stale_source_at_a_narrower_level_keeps_a_wider_source_from_being_looked_at() {
        use intuence_frame::sync::balance::{Element, Masks, Victim, busiest};
        let elements: Vec<Element> = (0..8).map(|_| Element::new()).collect();
        let masks = Masks::new(8).unwrap();
        let thread = 1024;
        // Processor 4 runs one thread; 5, its core's sibling, and 6 and 7 in its node, three each.
        for (cpu, held) in [1u8, 1, 1, 1, 1, 3, 3, 3].into_iter().enumerate() {
            let waiting = held - 1;
            let load = Load {
                runnable: held,
                waiting,
                load: u32::from(held) * thread,
                lightest: if waiting == 0 { 0 } else { 1024 },
                cold: waiting != 0,
            };
            elements[cpu].publish(cpu, load, &masks.crowded);
        }
        let all: Vec<u32> = (0..8).collect();
        let levels: [&[u32]; 3] = [&[4, 5], &[4, 5, 6, 7], &all];
        let periods = [1, 16, 16];
        let element = |cpu: u32| elements.get(cpu as usize);
        let worth = |load: Load, level: usize| worth_a_look(thread, load, 1024, level == 2);
        // The words of 5 and 6 stay wrong: a look at either moves nothing. A look at 7 would move.
        let mut passed = PassOver::NONE;
        let mut at_the_node = Vec::new();
        for tick in 1..=128u64 {
            let is_due = |level: usize| periods.get(level).is_some_and(|&p| due(tick, p));
            let victim = busiest(
                4,
                &masks.crowded,
                &levels,
                is_due,
                element,
                |cpu, level| !passed.refuses(cpu, level),
                worth,
            );
            if let Some(Victim { cpu, level: 1 }) = victim {
                at_the_node.push(cpu);
            }
            let look = victim.map(|v| (v.cpu, v.level, v.cpu == 7));
            passed = passed.after(is_due, look);
        }
        // Eight looks at the node in 128 ticks, every one at processor 6, none at 7.
        assert_eq!(at_the_node, [6; 8]);
    }

    /// TASKS item 203, with `busiest` as the periodic pull calls it: the only source worth a look
    /// at its level, passed over, sends the look to a wider due level, or to none.
    #[test]
    fn the_only_source_worth_a_look_passed_over_sends_the_look_wider_or_nowhere() {
        use intuence_frame::sync::balance::{Element, Masks, Victim, busiest};
        let elements: Vec<Element> = (0..8).map(|_| Element::new()).collect();
        let masks = Masks::new(8).unwrap();
        let thread = 1024;
        // Processor 4 runs one thread, processor 6 beside it in its node three, and processor 0,
        // beyond the node, four.
        for (cpu, held) in [4u8, 1, 1, 1, 1, 1, 3, 1].into_iter().enumerate() {
            let waiting = held - 1;
            let load = Load {
                runnable: held,
                waiting,
                load: u32::from(held) * thread,
                lightest: if waiting == 0 { 0 } else { 1024 },
                cold: waiting != 0,
            };
            elements[cpu].publish(cpu, load, &masks.crowded);
        }
        let all: Vec<u32> = (0..8).collect();
        // Processor 4's core {4, 5}, its node {4..8} and the machine; the machine's level
        // crosses a node.
        let levels: [&[u32]; 3] = [&[4, 5], &[4, 5, 6, 7], &all];
        let element = |cpu: u32| elements.get(cpu as usize);
        let worth = |load: Load, level: usize| worth_a_look(thread, load, 1024, level == 2);
        let look = |due: &dyn Fn(usize) -> bool, passed: PassOver| {
            busiest(
                4,
                &masks.crowded,
                &levels,
                due,
                element,
                |cpu, level| !passed.refuses(cpu, level),
                worth,
            )
        };
        let every = |_: usize| true;
        let to_the_node = |level: usize| level <= 1;
        // Not passed over: processor 6, the only one worth a look in the node.
        assert_eq!(
            look(&every, PassOver::NONE),
            Some(Victim { cpu: 6, level: 1 })
        );
        // Passed over at the node: the look goes to the machine's level, to processor 0.
        assert_eq!(
            look(&every, PassOver::of(6, 1)),
            Some(Victim { cpu: 0, level: 2 })
        );
        // With the machine's level not due, to none.
        assert_eq!(look(&to_the_node, PassOver::of(6, 1)), None);
        // Passed over at another level, processor 6 is still looked at in the node.
        assert_eq!(
            look(&every, PassOver::of(6, 2)),
            Some(Victim { cpu: 6, level: 1 })
        );
    }

    /// S9: load is weight over capacity, and capacity 0 is the heaviest there is.
    #[test]
    fn load_is_scaled_by_capacity() {
        assert_eq!(scaled(16, 1024), 16);
        assert_eq!(scaled(16, 512), 32);
        assert_eq!(scaled(16, 341), 48);
        assert_eq!(scaled(16, 0), 16 * 1024);
        assert_eq!(scaled(0, 1024), 0);
        assert_eq!(scaled(u32::MAX, 1), u32::MAX);
        // A slower processor with the same threads is the more loaded.
        assert!(scaled(24, 600) > scaled(24, 1024));
    }

    /// TASKS item 208 and its review's R208-4: a look at another level that moved nothing replaces
    /// a pass-over, whether its level was due or not (R1's mechanism); its own level's next look, a
    /// move, or a tick with no look does not count.
    #[test]
    fn a_pass_over_replaced_by_a_look_at_another_level_is_counted() {
        let wide = PassOver::of(6, 1);
        assert!(wide.replaced_by(Some((2, 0, false))));
        assert!(!wide.replaced_by(Some((2, 0, true))), "a move ends it");
        assert!(!wide.replaced_by(None), "no look");
        assert!(
            !wide.replaced_by(Some((7, 1, false))),
            "its level's own look"
        );
        assert!(
            !PassOver::NONE.replaced_by(Some((2, 0, false))),
            "nothing set"
        );
    }

    /// TASKS item 208: a periodic look is counted as drawn by a stale word only if the word it
    /// read passes S7.3's rule and the word now does not, against the same own load.
    #[test]
    fn a_periodic_look_drawn_by_a_word_gone_stale_is_counted() {
        let word = Load {
            runnable: 3,
            waiting: 2,
            load: 3072,
            lightest: 1024,
            cold: true,
        };
        let ran = Load {
            cold: false,
            lightest: 0,
            ..word
        };
        assert!(periodic_stale(word, ran, 1024, 1024, false));
        assert!(
            !periodic_stale(word, word, 1024, 1024, false),
            "the word right"
        );
        assert!(
            !periodic_stale(ran, ran, 1024, 1024, false),
            "a word that drew nothing"
        );
        let lighter = Load {
            runnable: 2,
            waiting: 1,
            load: 2048,
            ..word
        };
        assert!(periodic_stale(word, lighter, 1024, 1024, false));
        assert!(
            !periodic_stale(word, ran, 4096, 1024, false),
            "nothing drawn against a heavier puller"
        );
        // The review's R208-8: a word without a surplus draws nothing, a level that crosses a node
        // needs half as much again, and the puller's capacity scales the thread's weight.
        let alone = Load {
            runnable: 1,
            waiting: 0,
            ..word
        };
        assert!(!periodic_stale(alone, ran, 0, 1024, false), "no surplus");
        let near = Load { load: 2304, ..word };
        assert!(periodic_stale(near, ran, 1024, 1024, false));
        assert!(
            !periodic_stale(near, ran, 1024, 1024, true),
            "1280 is not half as much again as 1024"
        );
        assert!(
            !periodic_stale(word, ran, 1024, 512, false),
            "at half capacity the thread weighs 2048"
        );
    }

    /// TASKS item 208: an idle look is counted as drawn by a stale word only if the word showed a
    /// surplus and the queue now has none.
    #[test]
    fn an_idle_look_drawn_by_a_word_gone_stale_is_counted() {
        let word = Load {
            runnable: 2,
            waiting: 1,
            load: 2048,
            lightest: 0,
            cold: false,
        };
        let ran = Load { waiting: 0, ..word };
        let blocked = Load {
            runnable: 1,
            load: 1024,
            ..word
        };
        assert!(idle_stale(word, ran));
        assert!(idle_stale(word, blocked));
        assert!(!idle_stale(word, word), "the word right");
        assert!(!idle_stale(ran, ran), "a word that drew nothing");
    }
}
