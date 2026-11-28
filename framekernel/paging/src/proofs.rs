//! Kani's proofs of `origin-paging`'s page tables (CLAUDE.md §73; TASKS item 156; rows S73-02
//! and S73-12). Built only by `cargo kani` (`cfg(kani)`), which no build of the kernel, the
//! loader or any image sets.
//!
//! # What is proved, and within which bounds
//!
//! | Harness | Proves, for every input within its bounds |
//! |---|---|
//! | [`translate_is_the_leaf_view`] (H1) | `translate` gives the leaf view of the walk, `None` wherever the walk leaves the tables the memory holds, and never panics or reads out of bounds |
//! | [`the_pool_keeps_the_contract`] (H2) | `TablePool` hands out each frame once, in order, zeroed, and holds exactly what it handed out: `TableMemory`'s contract |
//! | [`map_large_writes_its_walk`] (H3) | `map_large` writes nothing of a held table off its walk, and nothing in a table it was handed but the entry on it. On its walk a link may gain the user bit and nothing else; each table handed out is linked in, in order, present, writable, and user if the page is; the leaf is the frame and the attributes asked, never writable and executable. A page already mapped, or under a large page, is refused, and a refusal writes no leaf |
//! | [`map_large_refusing_tables`] (H3) | the same when the memory may refuse any table: a refusal leaves only links to the tables it was handed |
//! | [`unmap_removes_its_leaf`] (H4) | `unmap` writes nothing off its walk, refuses where there is no leaf, and otherwise clears exactly the leaf and returns its frame |
//! | [`protect_changes_only_the_rights`] (H5) | `protect` writes nothing off its walk, changes only a 4 KiB leaf's R/W and XD bits, to the access asked, and says whether it changed them |
//! | [`map_user_refuses_the_kernel_half`] (H7) | `map_user` refuses every address of the kernel half before it reads or takes a table |
//! | [`index_selects_its_levels_nine_bits`] (H8) | `index` names an entry, and changes with exactly the nine bits of its level, for any address and level |
//!
//! **The memory.** `TablePool` is proved to keep `TableMemory`'s contract (H2). Every other
//! harness runs on [`Model`], which keeps that contract and promises nothing more: its frame `i`
//! is at `base + i * PAGE`, it holds the first `used`, it hands out the next one (zeroed) or,
//! when the harness lets it, refuses whenever Kani chooses. Each table is its own object
//! (`[&Table; N]`), so that a table's identity is a pointer and not an offset into one large
//! object.
//!
//! **The tables' contents.** H1's tables are zero except at the four entries a walk of its
//! address can read in each, at any depth, which hold values Kani chooses ([`seed`]). The
//! operation harnesses build their walk ([`build_walk`]): table `d` holds the entry read at
//! depth `d`, the entries above the last are links to the next table, and the last is any value
//! but a link to one of the model's frames. Their frame check ([`observers`]) gives one more
//! entry of each table on the walk a value Kani chooses, at an index Kani chooses off the walk.
//!
//! # The bounds
//!
//! - **H1:** two tables. A walk may read a table twice, and two levels that share a table at one
//!   index see one entry, where the processor would let them differ.
//! - **The operations (H3 to H5): indices bounded** (the coordinating session's ruling of Q13 on
//!   2026-11-28). Their address ([`bounded_address`]) leaves free:
//!   - the offset, bits 11:0;
//!   - the two low bits of each 9-bit index;
//!   - bit 47, which is the half;
//!   - bits 63:48.
//!
//!   Each index's other seven bits (six at the PML4E, whose bit 8 is bit 47) are the fixed
//!   pattern `1010101`, the same at every level, so that two levels' indices may be equal or
//!   differ. An observer's index ([`bounded_index`]) leaves bits 0, 1, 7 and 8 free. A
//!   defect that sets a bound bit to the value the pattern gives it cannot be seen: a forced 1
//!   at bits 2, 4, 6 or 8, a forced 0 at bits 3, 5 or 7, or two equal bits swapped. H1 and H8
//!   keep every index free.
//! - **Walks read no table twice:** the walks the operation harnesses build are trees, as the
//!   builder's are (the host test `the_builder_links_each_table_once`).
//! - **`map_large`'s walks** have each depth from 1 to 4, and the model holds `4 - n` tables to
//!   hand out to a walk of `n`: enough for any depth.
//!
//! # The argument the operation proofs rest on
//!
//! These harnesses prove what an operation writes. "The translation of every other address is
//! unchanged" is not proved by Kani. It follows from:
//! 1. their frame checks;
//! 2. H1;
//! 3. `translate` and every operation read only the entries on their own walk;
//! 4. the builder links no table twice, so another address's walk shares only links with this
//!    one.
//!
//! (3) and (4) are this argument's premises, shown by host tests and not proved:
//! `reference::tests::a_walk_and_each_operation_read_only_their_own_walk` and
//! `reference::tests::the_builder_links_each_table_once`.
//!
//! The bounded indices rest on this: the operations use an index only to choose an entry, and
//! every one of them computes it with [`index`] (through `slot`), which H8 proves for every
//! address and level, and which H1 uses with free indices.
//!
//! # How they run
//!
//! **Reachability checks are off** (`--no-assertion-reach-checks`, through xtask's
//! `ProofFile::kani_args`, ruling Q8 on the contract): with them, H1 alone passes 5 minutes. Without them,
//! a harness whose assumptions excluded every input would still verify. So each harness has a
//! control that must make it fail, and cover properties that must each be satisfied. They show
//! the walk's outcomes are reached:
//! - H1: a non-canonical address; not present at each of the four levels; a table not held; a
//!   4 KiB, a 2 MiB and a 1 GiB leaf; a walk that reads a table twice;
//! - each operation: success and refusal, and the kinds named in each harness.
//!
//! **`protect`** stubs core's `AtomicU64::try_update` with `try_update_once` (in
//! `proofs/try_update_once.rs`): one load, the closure, one store. In Kani's model atomics are sequential and the compare-exchange never
//! fails, so this is what `try_update` does there. It saves a loop Kani cannot bound cheaply:
//! unstubbed, the harness passes 5 minutes, and 41 GB at depth 4.
//!
//! # Not proved
//!
//! - `map` for 4 KiB pages, and its refusal when a table is refused: every form tried passed 5
//!   minutes or 8 GB (TASKS item 156's figures; its path alone, 282 s and 26.6 GB). By reading,
//!   not by proof: `map` and `map_large` are the one function `map_at`, whose loop over
//!   `next_table` and whose leaf's store `map_large`'s proofs cover at the levels above the PDE;
//!   the 4 KiB form takes one more turn of that loop and stores its leaf one level lower.
//! - `split_large`: its 512 stores into the new table take Kani past 5 minutes before any
//!   solving starts, and its least form tried used 14.2 GB.
//! - `leaf_census`, `leaf_sizes`, `reserve_upper_half`, `upper_half`, `set_upper_half`,
//!   `same_kernel_half` and `kernel_half_is_complete`: each reads or writes all 512 entries of a
//!   table, or the 256 of the kernel half.
//! - `map_range`, `reserve_tables`, `prepare_user` and `make_tables`: each walks the pages or the
//!   2 MiB steps of a range. `TablePool::extend`.
//! - Sequences of operations, and another writer (the processor's accessed and dirty bits)
//!   during one.
//!
//! Their host tests, and `reference`'s, stay.

#![forbid(unsafe_code)]

mod try_update_once;

use super::*;

/// A `TableMemory` that keeps the trait's contract and promises nothing more.
struct Model<'a, const N: usize> {
    tables: [&'a Table; N],
    base: u64,
    used: usize,
    /// Whether `allocate_table` may refuse before the tables run out.
    refuse: bool,
}

impl<const N: usize> TableMemory for Model<'_, N> {
    fn allocate_table(&mut self) -> Option<u64> {
        if self.used >= N || (self.refuse && kani::any()) {
            return None;
        }
        let addr = self.base + self.used as u64 * PAGE;
        self.used += 1;
        Some(addr)
    }

    fn table(&self, addr: u64) -> Option<&Table> {
        let offset = addr.checked_sub(self.base)?;
        if offset % PAGE != 0 {
            return None;
        }
        let i = offset / PAGE;
        if i >= self.used as u64 {
            return None;
        }
        Some(self.tables[i as usize])
    }
}

/// A zeroed table, with no loop.
fn zero() -> Table {
    [const { AtomicU64::new(0) }; ENTRIES]
}

/// A frame-aligned base below 2^52 for `n` tables, so that a link can name each of them.
fn any_base(n: usize) -> u64 {
    let base: u64 = kani::any();
    kani::assume(base % PAGE == 0 && base <= (1 << 52) - n as u64 * PAGE);
    base
}

/// Gives each of the four entries a walk of `virt` can read in each of the first `held` tables,
/// at any depth, a value Kani chooses. A walk of `virt` reads no other entry.
fn seed<const N: usize>(tables: [&Table; N], held: usize, virt: u64) {
    let mut t = 0;
    while t < N {
        if t < held {
            let mut level = 0;
            while level < 4 {
                tables[t][index(virt, level)].store(kani::any(), Ordering::Relaxed);
                level += 1;
            }
        }
        t += 1;
    }
}

/// How the leaf view's walk ended.
#[derive(Clone, Copy, PartialEq, Eq)]
enum End {
    NonCanonical,
    /// Not present at that many entries read.
    NotPresent(u8),
    Unheld,
    /// A leaf at that level.
    Leaf(u32),
}

/// The leaf view of a walk, written from the crate's documentation (the first lines of the
/// module and `translate`'s): a canonical address; each table read held; each entry present; a
/// PML4E always a link; a PDPTE or PDE with bit 7 a 1 GiB or 2 MiB leaf; the leaf's own bits
/// give the rights. Also how it ended, and whether it read a table twice.
fn leaf_view(mem: &impl TableMemory, root: u64, virt: u64) -> (Option<Translation>, End, bool) {
    let top = (virt as i64) >> 47;
    if top != 0 && top != -1 {
        return (None, End::NonCanonical, false);
    }
    let mut seen = [u64::MAX; 4];
    let mut again = false;
    let mut table = root;
    let mut level = 3u32;
    let mut n = 0;
    loop {
        let Some(t) = mem.table(table) else {
            return (None, End::Unheld, again);
        };
        let mut i = 0;
        while i < 4 {
            again |= seen[i] == table;
            i += 1;
        }
        seen[n] = table;
        n += 1;
        let e = t[((virt >> (12 + 9 * level)) & 0x1FF) as usize].load(Ordering::Relaxed);
        if e & 1 == 0 {
            return (None, End::NotPresent(n as u8), again);
        }
        if level == 0 || (level <= 2 && e & (1 << 7) != 0) {
            let size = PAGE << (9 * level);
            let leaf = Translation {
                phys: (e & 0x000F_FFFF_FFFF_F000 & !(size - 1)) | (virt & (size - 1)),
                size,
                writable: e & 2 != 0,
                executable: e >> 63 == 0,
                user: e & 4 != 0,
                global: e & (1 << 8) != 0,
                uncached: e & 0x18 == 0x18,
            };
            return (Some(leaf), End::Leaf(level), again);
        }
        table = e & 0x000F_FFFF_FFFF_F000;
        level -= 1;
    }
}

/// H1: over two tables of any contents along the walk, any root and any address, `translate`
/// is the leaf view.
#[kani::proof]
#[kani::unwind(5)]
fn translate_is_the_leaf_view() {
    let (a, b) = (zero(), zero());
    let tables = [&a, &b];
    let base = any_base(2);
    let used = kani::any_where(|&u: &usize| u <= 2);
    let virt: u64 = kani::any();
    seed(tables, used, virt);
    let mem = Model {
        tables,
        base,
        used,
        refuse: false,
    };
    let space = AddressSpace { root: kani::any() };
    let got = space.translate(&mem, virt);
    let (want, end, again) = leaf_view(&mem, space.root, virt);
    kani::cover(end == End::NonCanonical, "a non-canonical address");
    kani::cover(end == End::NotPresent(1), "not present: the PML4E");
    kani::cover(end == End::NotPresent(2), "not present: the PDPTE");
    kani::cover(end == End::NotPresent(3), "not present: the PDE");
    kani::cover(end == End::NotPresent(4), "not present: the PTE");
    kani::cover(end == End::Unheld, "a table not held");
    kani::cover(end == End::Leaf(0), "a 4 KiB leaf");
    kani::cover(end == End::Leaf(1), "a 2 MiB leaf");
    kani::cover(end == End::Leaf(2), "a 1 GiB leaf");
    kani::cover(again, "a walk that reads a table twice");
    kani::assert(got == want, "translate is the leaf view");
}

/// H2: `TablePool`, over two tables of any contents at one entry each, any base frame below
/// 2^52 (its documented precondition, with room for the run).
#[kani::proof]
#[kani::unwind(513)]
fn the_pool_keeps_the_contract() {
    let tables = [const { [const { AtomicU64::new(0) }; ENTRIES] }; 2];
    for t in &tables {
        t[kani::any_where(|&j: &usize| j < ENTRIES)].store(kani::any(), Ordering::Relaxed);
    }
    let base = any_base(2);
    let mut mem = TablePool::new(&tables, base);
    let addr: u64 = kani::any();
    kani::assert(mem.table(addr).is_none(), "a fresh pool holds nothing");
    let a = mem.allocate_table();
    let b = mem.allocate_table();
    let c = mem.allocate_table();
    kani::assert(
        a == Some(base) && b == Some(base + PAGE) && c.is_none(),
        "each frame once, in order",
    );
    let i: usize = kani::any_where(|&i: &usize| i < ENTRIES);
    let held: u64 = if kani::any() { base } else { base + PAGE };
    kani::assert(
        mem.table(held)
            .is_some_and(|t| t[i].load(Ordering::Relaxed) == 0),
        "a table handed out is zeroed",
    );
    kani::assert(
        mem.table(addr).is_some() == (addr == base || addr == base + PAGE),
        "the pool holds exactly what it handed out",
    );
    kani::cover(mem.table(addr).is_some(), "a held table");
}

/// Where the operation harnesses put their tables: table `d` is the frame `BASE + d * PAGE`.
const BASE: u64 = 0x10_0000;

/// The bits of an operation harness's address that Kani chooses (the module's bounds).
const FREE: u64 = 0xFFFF_8000_0000_0FFF | (0b11 << 12) | (0b11 << 21) | (0b11 << 30) | (0b11 << 39);
/// The fixed bits of each index: bits 8 to 2 are `1010101` at every level, bit 8 of the PML4E's
/// (address bit 47) being free.
const PATTERN: u64 = (0x154 << 12) | (0x154 << 21) | (0x154 << 30) | (0x054 << 39);

/// An address with only the [`FREE`] bits Kani's.
fn bounded_address() -> u64 {
    (kani::any::<u64>() & FREE) | PATTERN
}

/// An index whose bits 0, 1, 7 and 8 are Kani's and whose others are the pattern's.
fn bounded_index() -> usize {
    ((kani::any::<usize>() & 0x183) | (0x154 & !0x183)) as usize
}

/// A walk an operation harness built: table `d` holds `entries[d]`, read at depth `d`, for
/// `d < n`.
#[derive(Clone, Copy)]
struct Built {
    n: usize,
    entries: [u64; 4],
}

impl Built {
    fn last(&self) -> u64 {
        self.entries[self.n - 1]
    }

    /// The level of the last entry read (3: the PML4E).
    fn level(&self) -> u32 {
        4 - self.n as u32
    }

    /// The walk ends at a present leaf.
    fn leaf(&self) -> bool {
        let e = self.last();
        e & PRESENT != 0 && (self.level() == 0 || (self.level() <= 2 && e & LARGE != 0))
    }
}

/// Builds a walk of `virt` of exactly `n` entries from the root, table 0, with values Kani
/// chooses. The first `n - 1` are present links, each to the next table and not a leaf. The last
/// is any value but a link to one of the model's `N` frames. So the walk reads no table twice.
fn build_walk<const N: usize>(tables: [&Table; N], n: usize, virt: u64) -> Built {
    let mut entries = [0u64; 4];
    let mut d = 0;
    while d < 4 {
        if d < n {
            let level = 3 - d as u32;
            let mut e: u64 = kani::any();
            if d + 1 < n {
                e = (e & !ADDRESS) | PRESENT | (BASE + (d as u64 + 1) * PAGE);
                if level <= 2 {
                    e &= !LARGE;
                }
            } else {
                let link = e & PRESENT != 0 && level > 0 && (level == 3 || e & LARGE == 0);
                let target = e & ADDRESS;
                kani::assume(!(link && target >= BASE && target < BASE + N as u64 * PAGE));
            }
            tables[d][index(virt, level)].store(e, Ordering::Relaxed);
            entries[d] = e;
        }
        d += 1;
    }
    Built { n, entries }
}

/// An entry of each table on the walk, off it, at an index Kani chooses (bounded), given a value
/// Kani chooses: the frame check's observers.
fn observers<const N: usize>(
    tables: [&Table; N],
    virt: u64,
    walk: &Built,
) -> ([usize; N], [u64; N]) {
    let mut at = [0usize; N];
    let mut value = [0u64; N];
    let mut k = 0;
    while k < N {
        if k < walk.n {
            let j = bounded_index();
            kani::assume(j != index(virt, 3 - k as u32));
            let v: u64 = kani::any();
            tables[k][j].store(v, Ordering::Relaxed);
            at[k] = j;
            value[k] = v;
        }
        k += 1;
    }
    (at, value)
}

/// Every observer still holds its value.
fn unchanged<const N: usize>(
    tables: [&Table; N],
    walk: &Built,
    seen: &([usize; N], [u64; N]),
) -> bool {
    let mut k = 0;
    let mut same = true;
    while k < N {
        if k < walk.n {
            same &= tables[k][seen.0[k]].load(Ordering::Relaxed) == seen.1[k];
        }
        k += 1;
    }
    same
}

/// The entry `i` of the model's table `t`, as it is now, read one table at a time.
fn entry_now<const N: usize>(tables: [&Table; N], t: usize, i: usize) -> u64 {
    let mut k = 0;
    let mut v = 0;
    while k < N {
        if k == t {
            v = tables[k][i].load(Ordering::Relaxed);
        }
        k += 1;
    }
    v
}

/// The last entry of the built walk, as it is now.
fn last_now<const N: usize>(tables: [&Table; N], walk: &Built, virt: u64) -> u64 {
    entry_now(tables, walk.n - 1, index(virt, walk.level()))
}

fn any_access() -> Access {
    match kani::any_where(|&a: &u8| a < 3) {
        0 => Access::Read,
        1 => Access::ReadWrite,
        _ => Access::ReadExecute,
    }
}

fn any_attributes() -> Attributes {
    Attributes {
        access: any_access(),
        user: kani::any(),
        global: kani::any(),
        cache: if kani::any() {
            Cache::WriteBack
        } else {
            Cache::Uncached
        },
    }
}

/// The rights an access asks for, from `Access`'s documentation.
fn rights(access: Access) -> u64 {
    match access {
        Access::Read => NO_EXECUTE,
        Access::ReadWrite => WRITABLE | NO_EXECUTE,
        Access::ReadExecute => 0,
    }
}

/// The leaf `map` should write, from `Attributes`' and `Cache`'s documentation.
fn leaf_asked(phys: u64, a: Attributes, large: bool) -> u64 {
    phys | PRESENT
        | rights(a.access)
        | if a.user { USER } else { 0 }
        | if a.global { GLOBAL } else { 0 }
        | if a.cache == Cache::Uncached {
            PCD | PWT
        } else {
            0
        }
        | if large { LARGE } else { 0 }
}

/// What `map` (`map_large` with `large`) wrote on a built walk of `n` entries, checked at the
/// entries the walk fixes, with `made` tables handed out.
#[allow(clippy::too_many_arguments)]
fn map_path(
    tables: [&Table; 4],
    walk: &Built,
    n: usize,
    virt: u64,
    attributes: Attributes,
    phys: u64,
    large: bool,
    result: Result<(), MapError>,
    made: usize,
) {
    let target = u32::from(large);
    let last_level = 4 - n as u32;
    let last = walk.entries[n - 1];
    let user_bit = if attributes.user { USER } else { 0 };
    let link = |t: usize| (BASE + t as u64 * PAGE) | PRESENT | WRITABLE | user_bit;
    let mut d = 0;
    while d + 1 < n {
        let now = entry_now(tables, d, index(virt, 3 - d as u32));
        let was = walk.entries[d];
        kani::assert(
            now == was || (attributes.user && now == was | USER),
            "a link map passes gains at most the user bit",
        );
        d += 1;
    }
    let opens = last & PRESENT == 0 && last_level >= target;
    match result {
        Ok(()) => {
            kani::assert(
                opens,
                "a page already mapped, or under a large page, is refused",
            );
            let k = (last_level - target) as usize;
            kani::assert(made == k, "map takes a table for each level it opens");
            let mut j = 0;
            while j < 3 {
                if j < k {
                    let (t, level) = if j == 0 {
                        (n - 1, last_level)
                    } else {
                        (n + j - 1, last_level - j as u32)
                    };
                    kani::assert(
                        entry_now(tables, t, index(virt, level)) == link(n + j),
                        "each table handed out is linked in, in order",
                    );
                }
                j += 1;
            }
            let t = if k == 0 { n - 1 } else { n + k - 1 };
            let leaf = entry_now(tables, t, index(virt, target));
            kani::assert(
                leaf == leaf_asked(phys, attributes, large),
                "the leaf is the frame and the attributes asked",
            );
            kani::assert(
                !(leaf & WRITABLE != 0 && leaf & NO_EXECUTE == 0),
                "never writable and executable",
            );
        }
        Err(_) => {
            let now = entry_now(tables, n - 1, index(virt, last_level));
            kani::assert(
                (made == 0 && (now == last || (attributes.user && now == last | USER)))
                    || (made > 0 && opens && now == link(n)),
                "a refusal writes its walk's last entry only to link a table it was handed",
            );
            let mut j = 0;
            while j < 3 {
                if j < made {
                    let level = last_level - 1 - j as u32;
                    let x = entry_now(tables, n + j, index(virt, level));
                    kani::assert(
                        if j + 1 < made {
                            x == link(n + j + 1)
                        } else {
                            x == 0
                        },
                        "a refusal writes no leaf",
                    );
                }
                j += 1;
            }
        }
    }
}

/// H3 on a built walk of `n` entries (`None`: Kani's choice of 1 to 4), with `4 - n` tables to
/// hand out, refused at will with `refuse`. Returns the result and how many tables were taken,
/// for each harness's covers.
fn map_harness(n: Option<usize>, large: bool, refuse: bool) -> (Result<(), MapError>, usize) {
    let (a, b, c, d) = (zero(), zero(), zero(), zero());
    let tables = [&a, &b, &c, &d];
    let virt = bounded_address();
    let n = n.unwrap_or_else(|| kani::any_where(|&n: &usize| (1..=4).contains(&n)));
    let walk = build_walk(tables, n, virt);
    let seen = observers(tables, virt, &walk);
    let mut mem = Model {
        tables,
        base: BASE,
        used: n,
        refuse,
    };
    let mut space = AddressSpace { root: BASE };
    let attributes = any_attributes();
    let phys: u64 = kani::any();
    let result = if large {
        space.map_large(&mut mem, virt, phys, attributes)
    } else {
        space.map(&mut mem, virt, phys, attributes)
    };
    let made = mem.used - n;
    kani::assert(
        unchanged(tables, &walk, &seen),
        "map writes no entry of a held table off its walk",
    );
    let mut t = 0;
    while t < 4 {
        if t >= n && t < mem.used {
            let i = bounded_index();
            let x = tables[t][i].load(Ordering::Relaxed);
            kani::assert(
                x == 0 || i == index(virt, 0) || i == index(virt, 1) || i == index(virt, 2),
                "a table map was handed holds nothing off its walk",
            );
        }
        t += 1;
    }
    let mut nn = 1;
    while nn <= 4 {
        if nn == n {
            map_path(
                tables, &walk, nn, virt, attributes, phys, large, result, made,
            );
        }
        nn += 1;
    }
    (result, made)
}

/// H3, 2 MiB, on a walk of any depth.
#[kani::proof]
#[kani::unwind(5)]
fn map_large_writes_its_walk() {
    let (result, made) = map_harness(None, true, false);
    kani::cover(
        result.is_ok() && made == 2,
        "mapped through two tables handed out",
    );
    kani::cover(
        result.is_ok() && made == 0,
        "mapped in tables already there",
    );
    kani::cover(
        matches!(result, Err(MapError::AlreadyMapped(_))),
        "refused: mapped already",
    );
}

/// H3, 2 MiB, on a walk of any depth, with the memory refusing tables at will.
#[kani::proof]
#[kani::unwind(5)]
fn map_large_refusing_tables() {
    let (result, made) = map_harness(None, true, true);
    kani::cover(
        result.is_ok() && made == 2,
        "mapped through two tables handed out",
    );
    kani::cover(
        result == Err(MapError::OutOfMemory) && made > 0,
        "refused after taking a table",
    );
}

/// H4.
#[kani::proof]
#[kani::unwind(5)]
fn unmap_removes_its_leaf() {
    let (a, b, c, d) = (zero(), zero(), zero(), zero());
    let tables = [&a, &b, &c, &d];
    let virt = bounded_address();
    let n = kani::any_where(|&n: &usize| (1..=4).contains(&n));
    let walk = build_walk(tables, n, virt);
    let seen = observers(tables, virt, &walk);
    let mut mem = Model {
        tables,
        base: BASE,
        used: n,
        refuse: false,
    };
    let mut space = AddressSpace { root: BASE };
    let result = space.unmap(&mut mem, virt);
    kani::assert(
        unchanged(tables, &walk, &seen),
        "unmap writes no entry off its walk",
    );
    let now = last_now(tables, &walk, virt);
    match result {
        Ok(phys) => {
            kani::cover(walk.level() == 0, "a 4 KiB page unmapped");
            kani::cover(walk.level() == 1, "a 2 MiB page unmapped");
            let size = PAGE << (9 * walk.level());
            kani::assert(walk.leaf(), "unmap of nothing is refused");
            kani::assert(
                phys == walk.last() & ADDRESS & !(size - 1),
                "unmap returns the frame",
            );
            kani::assert(now == 0, "the leaf is gone");
        }
        Err(_) => {
            kani::cover(true, "refused");
            kani::assert(now == walk.last(), "a refused unmap writes nothing");
        }
    }
}

/// H5.
#[kani::proof]
#[kani::unwind(5)]
#[kani::stub(core::sync::atomic::Atomic::<u64>::try_update, try_update_once::try_update_once)]
fn protect_changes_only_the_rights() {
    let (a, b, c, d) = (zero(), zero(), zero(), zero());
    let tables = [&a, &b, &c, &d];
    let virt = bounded_address();
    let n = kani::any_where(|&n: &usize| (1..=4).contains(&n));
    let walk = build_walk(tables, n, virt);
    let seen = observers(tables, virt, &walk);
    let mut mem = Model {
        tables,
        base: BASE,
        used: n,
        refuse: false,
    };
    let mut space = AddressSpace { root: BASE };
    let access = any_access();
    let result = space.protect(&mut mem, virt, access);
    kani::assert(
        unchanged(tables, &walk, &seen),
        "protect writes no entry off its walk",
    );
    let now = last_now(tables, &walk, virt);
    match result {
        Ok(changed) => {
            kani::cover(changed, "rights changed");
            kani::cover(!changed, "the rights were already those");
            kani::assert(
                walk.leaf() && walk.level() == 0,
                "only a 4 KiB leaf is protected",
            );
            kani::assert(
                now == (walk.last() & !(WRITABLE | NO_EXECUTE)) | rights(access),
                "protect changes only the rights, to those asked",
            );
            kani::assert(
                changed == (now != walk.last()),
                "protect says whether it changed anything",
            );
        }
        Err(_) => {
            kani::cover(walk.leaf() && walk.level() == 1, "refused: a 2 MiB page");
            kani::assert(now == walk.last(), "a refused protect writes nothing");
        }
    }
}

/// H7: `map_user` refuses the kernel half before it reads or takes a table: the memory holds
/// none.
#[kani::proof]
fn map_user_refuses_the_kernel_half() {
    let mut mem: Model<'_, 0> = Model {
        tables: [],
        base: BASE,
        used: 0,
        refuse: true,
    };
    let mut space = AddressSpace { root: BASE };
    let virt: u64 = kani::any();
    kani::assume(virt >= 1 << 47);
    let result = space.map_user(&mut mem, virt, kani::any(), any_access());
    kani::cover(result.is_err(), "refused");
    kani::assert(
        result == Err(MapError::NonCanonical(virt)),
        "the kernel half is refused",
    );
    kani::assert(mem.used == 0, "no table taken");
}

/// H8: `index` names an entry and selects exactly the nine bits of its level, for any address,
/// level and bit.
#[kani::proof]
fn index_selects_its_levels_nine_bits() {
    let virt: u64 = kani::any();
    let level = kani::any_where(|&l: &u32| l <= 3);
    let bit = kani::any_where(|&b: &u32| b < 64);
    let i = index(virt, level);
    kani::assert(i < ENTRIES, "an index names an entry");
    let low = 12 + 9 * level;
    let flipped = index(virt ^ (1 << bit), level);
    kani::assert(
        (flipped != i) == (bit >= low && bit < low + 9),
        "an index changes with its level's nine bits and with no others",
    );
    kani::cover(flipped != i, "one of its bits");
    kani::cover(flipped == i, "another bit");
}
