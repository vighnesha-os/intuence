//! Kani's proofs of `origin-paging`'s page tables (CLAUDE.md §73; TASKS items 156, 196, 197
//! and 209; rows S73-02 and S73-12). Built only by `cargo kani` (`cfg(kani)`), which no build of
//! the kernel, the loader or any image sets.
//!
//! # What is proved, and within which bounds
//!
//! | Harness | Proves, for every input within its bounds |
//! |---|---|
//! | [`translate_is_the_leaf_view`] (H1) | `translate` gives the leaf view of the walk, `None` wherever the walk leaves the tables the memory holds, and never panics or reads out of bounds |
//! | [`the_pool_keeps_the_contract`] (H2) | `TablePool` hands out each frame once, in order, zeroed, and holds exactly what it handed out: `TableMemory`'s contract |
//! | [`map_large_refuses_a_misaligned_page`] (H3) | `map_large` refuses an address or a frame that is not 2 MiB-aligned, before it takes a table or a read of one can change its answer |
//! | [`unmap_removes_its_leaf`] (H4) | `unmap` gives exactly what the walk and the address call for: `NotMapped` where there is no leaf, `Misaligned` where the address is not the leaf's page base, and otherwise the leaf's frame, the leaf cleared. It keeps every link on its walk, leaves every other entry of the walk's tables as the harness gave it (zero, but one of each table that holds any value at one of 16 indices: the bounds), and takes no table |
//! | [`protect_changes_only_the_rights`] (H5) | `protect` gives exactly what the walk and the address call for: `Misaligned`, `NotMapped` or `LargePage`, in that order, and otherwise a 4 KiB leaf whose R/W and XD bits are now those asked, nothing else in it changed, and whether they changed. It keeps every link on its walk, leaves every other entry of the walk's tables as the harness gave it (zero, but one of each table that holds any value at one of 16 indices: the bounds), and takes no table |
//! | [`map_user_refuses_the_kernel_half`] (H7) | `map_user` refuses every address of the kernel half, before it takes a table or a read of one can change its answer |
//! | [`index_selects_its_levels_nine_bits`] (H8) | `index` names an entry, and changes with exactly the nine bits of its level, for any address and level |
//! | [`extend_takes_exactly_a_run_apart`] (H9) | `TablePool::extend` takes a second run exactly when none was added, its base is a frame's address, it ends by 2^52, and it ends by the first run's start or starts at or after the first run's end. It then holds that run, from its first frame; otherwise it changes nothing. The first run never changes |
//! | [`map_refuses_a_user_page_in_the_kernel_half`] (H10) | `map` and `map_large` refuse a user page in the kernel half, before they take a table or a read of one can change their answer: `Misaligned` for an address or a frame not aligned to the page, in that order, and otherwise `NonCanonical` |
//!
//! **The memory.** `TablePool` is proved to keep `TableMemory`'s contract with one run (H2), and
//! `extend` to take a second run only where each of its frames is below 2^52 and none is the
//! first run's (H9). H1, H3, H4, H5, H7 and H10 run on [`Model`], which keeps that contract and
//! promises nothing more: its frame `i` is at `base + i * PAGE`, it holds the first `used`, and
//! it hands out the next one, or `None` once its `N` tables are used. No harness lets it hand one
//! out: H1 only reads; H3, H7 and H10 give it one and assert that it is not taken (TASKS item
//! 209 for H3 and H7); and H4 and H5 assert that nothing was taken. (So the zeroing the
//! contract asks for is the harnesses': the tables past `used` are never written.) Each table
//! is its own object (`[&Table; N]`), so that a table's identity is a pointer and not an offset
//! into one large object.
//!
//! **The tables' contents.** H1's tables are zero except at the four entries a walk of its
//! address can read in each, at any depth, which hold values Kani chooses ([`seed`]). The
//! operation harnesses build their walk ([`build_walk`]): table `d` holds the entry read at
//! depth `d`, the entries above the last are links to the next table, and the last is any value
//! but a link to one of the model's frames. Their frame check has two parts. Every link on the
//! walk must keep its value. And every entry of each table on the walk but the walk's own must
//! keep what the harness gave it ([`unchanged`] reads all 512 of each): [`observers`] gives one
//! of them a value Kani chooses, at an index off the walk among the 16 that [`bounded_index`]
//! gives, and every other is zero.
//!
//! # The bounds
//!
//! - **H1:** two tables. A walk may read a table twice, and two levels that share a table at one
//!   index see one entry, where the processor would let them differ.
//! - **H2:** two tables, one entry of each given any value, and one run. Handing out a second
//!   run's tables and finding them again are not proved: the host tests
//!   `a_pool_takes_a_second_run_once_and_uses_it_after_the_first` and
//!   `a_pool_refuses_a_second_run_past_2_to_the_52_or_unaligned` show them.
//! - **H9:** runs of up to two tables each, the first with any number of them handed out. For
//!   longer runs, `extend`'s decision rests on `span`'s arithmetic: in `u128` a run's end is
//!   linear in its length and cannot wrap, so the comparisons H9 checks hold for any length.
//! - **The operations (H4 and H5): their address's indices are bounded** (the coordinating
//!   session's ruling of Q13 on 2026-11-28). Their address ([`bounded_address`]) leaves free:
//!   - the offset, bits 11:0;
//!   - the two low bits of each 9-bit index;
//!   - bit 47, which is the half;
//!   - bits 63:48.
//!
//!   Each index's other seven bits (six at the PML4E, whose bit 8 is bit 47) are the fixed
//!   pattern `1010101`, the same at every level, so that two levels' indices may be equal or
//!   differ. The address may also have its PTE index cleared (bits 20:12), or its PTE and PDE
//!   indices (bits 29:12): a large page's base, with any offset, without which `unmap` of a
//!   large page would only ever refuse.
//! - **Every entry off the walk is zero but the observers.** So a write off the walk of anything
//!   but zero is seen at every index of each table on the walk. A write that clears an entry, or
//!   that an entry's value decides, is seen only at the observer's index ([`bounded_index`]),
//!   which leaves bits 0, 1, 7 and 8 free and has the pattern's bits 2 to 6: 16 indices, 15 of
//!   them off the walk at most. That `unmap` and `protect` do neither at the other 496 rests on
//!   a reading (each writes only through the entry `leaf` returns) and on the host poisoning
//!   test, which gives every entry off the walk a value. Both wider forms passed 8 GB or
//!   5 minutes (TASKS item 156's figures): with every entry off the walk given one value Kani
//!   chooses in place of zero, `unmap`'s harness took 288 s and 9.21 GB, and `protect`'s passed
//!   5 minutes; with an observer's index free, 208 s and 10.75 GB, and 272 s and 14.75 GB.
//! - **What the bound cannot show.** A defect is not seen if it agrees with the right code on
//!   every address the bound gives:
//!   - in an index, for instance, a bit forced to the pattern's value (a 1 at bits 2, 4, 6 or 8,
//!     a 0 at bits 3, 5 or 7; at the PML4E, whose bit 8 is free, a forced bit 8 is seen), or two
//!     bits the pattern makes equal swapped;
//!   - in an alignment check, which reads the address's bits directly and not through `index`,
//!     a mask that differs from the right one only in bits the bound fixes: one that leaves out
//!     bit 15 of a 2 MiB page's mask, for instance, since every address the bound gives has bit
//!     14 set or bits 20:12 clear.
//!
//!   H1 and H8 keep every index free.
//! - **Walks read no table twice:** the walks the operation harnesses build are trees, as the
//!   builder's are (the host test `the_builder_links_each_table_once`).
//!
//! # The argument the operation proofs rest on
//!
//! These harnesses prove what an operation writes. "The translation of every other address is
//! unchanged" is not proved by Kani. It follows from:
//! 1. their frame checks;
//! 2. H1;
//! 3. `translate`, `unmap` and `protect` read only the entries on their own walk;
//! 4. the builder links no table twice, so another address's walk shares only links with this
//!    one.
//!
//! (3) and (4) are this argument's premises, shown by host tests and not proved:
//! `reference::tests::a_walk_and_each_operation_read_only_their_own_walk` (which also covers
//! `map`, `map_large`, `map_user`, `split_large`, and `reserve_tables` for one 2 MiB step) and
//! `reference::tests::the_builder_links_each_table_once`.
//!
//! The bounded indices rest on this: `unmap` and `protect` use an index only to choose an
//! entry, and compute it with [`index`] (through `slot`), which H8 proves for every address and
//! level, and which H1 uses with free indices. They read the address's other bits only to check
//! its half and its alignment.
//!
//! **The constants.** H4 and H5 state what they expect with the crate's own constants
//! (`ADDRESS`, `PRESENT`, `LARGE`, `WRITABLE`, `NO_EXECUTE`) and its `index`, so a wrong
//! constant is not seen by them. H1's leaf view writes the bits out and computes its own index,
//! so it sees a wrong constant in `translate`, but it follows `translate`'s own reading of the
//! bits. Whether those bits are the manuals' is shown by `reference`'s host tests, not here.
//!
//! # How they run
//!
//! **Reachability checks are off** (`--no-assertion-reach-checks`, through xtask's
//! `ProofFile::kani_args`, ruling Q8 on the contract): with them, H1 alone passes 5 minutes.
//! They would guard nothing here. Kani reports an assertion that no input reaches as
//! UNREACHABLE and still calls the harness SUCCESSFUL, and xtask reads the verdict, the failed
//! checks and the covers. What shows that a harness is not vacuous is:
//! - its cover properties, every one of which xtask requires to be satisfied;
//! - its controls, each of which must make it fail.
//!
//! The covers show that the outcomes are reached:
//! - H1: a non-canonical address; not present at each of the four levels; a table not held; a
//!   4 KiB, a 2 MiB and a 1 GiB leaf; a walk that reads a table twice;
//! - each operation: success at each leaf size it can meet, and each kind of refusal;
//! - H9: a run that ends at 2^52, and one beside the first, taken; each of the four refusals;
//! - H10: a 4 KiB and a 2 MiB user page in the kernel half; an address, then a frame, not
//!   aligned; a non-canonical address.
//!
//! **`protect`** stubs core's `AtomicU64::try_update` with `try_update_once` (in
//! `proofs/try_update_once.rs`): one load, the closure, one store. In Kani's model atomics are
//! sequential and the compare-exchange never fails, so this is what `try_update` does there. It
//! saves a loop Kani cannot bound cheaply: unstubbed, the harness passes 5 minutes, and 41 GB at
//! depth 4.
//!
//! **H4 and H5 unwind to 513,** for the frame check's pass over each table's 512 entries. Their
//! other loops need 5.
//!
//! # Not proved
//!
//! - `map` and `map_large`, beyond `map_large`'s refusal of a misaligned page and their refusal
//!   of a user page in the kernel half (H10): every form tried passed 5 minutes, 8 GB or the
//!   7.5 GB margin, with every cover satisfied (TASKS item 156's figures: `map_large`'s frame
//!   half alone over three tables, the least, 60 s and 7.88 GB; its path half 8.17 GB; `map`'s
//!   path half 282 s and 26.6 GB). Their refusals when a table is refused, likewise.
//! - `split_large`: its 512 stores into the new table take Kani past 5 minutes before any
//!   solving starts, and its least form tried used 14.2 GB.
//! - `leaf_census`, `leaf_sizes`, `reserve_upper_half`, `upper_half`, `set_upper_half`,
//!   `same_kernel_half` and `kernel_half_is_complete`: each reads or writes all 512 entries of a
//!   table, or the 256 of the kernel half.
//! - `map_range`, `reserve_tables`, `prepare_user` and `make_tables`: each walks the pages or the
//!   2 MiB steps of a range.
//! - `TablePool`'s hand-out and lookup of a second run's tables: H2 has one run, and H9 proves
//!   `extend`'s decision and what it holds, not the frames handed out after it.
//! - Sequences of operations, and another writer (the processor's accessed and dirty bits)
//!   during one.
//! - A write off the walk that clears an entry, or that another entry off it decides, at an
//!   index no observer sees: the frame check gives one entry of each table a value, at 16
//!   indices, and the others are zero. The host test
//!   `reference::tests::a_walk_and_each_operation_read_only_their_own_walk` gives every entry
//!   off the walk a value, and checks that each keeps it.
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
}

impl<const N: usize> TableMemory for Model<'_, N> {
    fn allocate_table(&mut self) -> Option<u64> {
        if self.used >= N {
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

/// The leaf view of a walk, written from the crate's documentation (the first lines of the
/// module and `translate`'s): a canonical address; each table read held; each entry present; a
/// PML4E always a link; a PDPTE or PDE with bit 7 a 1 GiB or 2 MiB leaf; the leaf's own bits
/// give the rights. It says through `how` how the walk ended (0 non-canonical; 1 to 4 not
/// present at that many entries read; 5 a table not held; 6, 7 and 8 a 4 KiB, 2 MiB and 1 GiB
/// leaf), and through `again` whether it read a table twice. (Written so, with out-parameters,
/// the harness takes 164 s; returning the same as a tuple with an enum, it took 518 s.)
fn spec_walk(
    mem: &impl TableMemory,
    root: u64,
    virt: u64,
    how: &mut u8,
    again: &mut bool,
) -> Option<Translation> {
    let top = (virt as i64) >> 47;
    if top != 0 && top != -1 {
        *how = 0;
        return None;
    }
    let mut seen = [u64::MAX; 4];
    let mut table = root;
    let mut level = 3u32;
    let mut n = 0;
    loop {
        let Some(t) = mem.table(table) else {
            *how = 5;
            return None;
        };
        let mut i = 0;
        while i < 4 {
            if seen[i] == table {
                *again = true;
            }
            i += 1;
        }
        seen[n] = table;
        n += 1;
        let e = t[((virt >> (12 + 9 * level)) & 0x1FF) as usize].load(Ordering::Relaxed);
        if e & 1 == 0 {
            *how = n as u8;
            return None;
        }
        if level == 0 || (level <= 2 && e & (1 << 7) != 0) {
            *how = 6 + level as u8;
            let size = PAGE << (9 * level);
            return Some(Translation {
                phys: (e & 0x000F_FFFF_FFFF_F000 & !(size - 1)) | (virt & (size - 1)),
                size,
                writable: e & 2 != 0,
                executable: e >> 63 == 0,
                user: e & 4 != 0,
                global: e & (1 << 8) != 0,
                uncached: e & 0x18 == 0x18,
                write_combining: e & (0x18 | if level == 0 { 1 << 7 } else { 1 << 12 }) == 0x08,
            });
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
    let mem = Model { tables, base, used };
    let space = AddressSpace { root: kani::any() };
    let got = space.translate(&mem, virt);
    let (mut how, mut again) = (u8::MAX, false);
    let want = spec_walk(&mem, space.root, virt, &mut how, &mut again);
    kani::cover(how == 0, "a non-canonical address");
    kani::cover(how == 1, "not present: the PML4E");
    kani::cover(how == 2, "not present: the PDPTE");
    kani::cover(how == 3, "not present: the PDE");
    kani::cover(how == 4, "not present: the PTE");
    kani::cover(how == 5, "a table not held");
    kani::cover(how == 6, "a 4 KiB leaf");
    kani::cover(how == 7, "a 2 MiB leaf");
    kani::cover(how == 8, "a 1 GiB leaf");
    kani::cover(again, "a walk that reads a table twice");
    kani::assert(got == want, "translate is the leaf view");
}

/// H2: `TablePool`, over two tables of any contents at one entry each, and any frame-aligned
/// base below 2^52. That keeps `new`'s documented preconditions (a frame-aligned base, and a run
/// that ends by 2^52) and lets a link name either table.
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

/// An address with only the [`FREE`] bits Kani's, or the same with bits 20:12 or 29:12
/// cleared: a 2 MiB or 1 GiB page's base, with any offset, which the pattern alone would never
/// give.
fn bounded_address() -> u64 {
    let virt = (kani::any::<u64>() & FREE) | PATTERN;
    let indices = |size: u64| (size - 1) & !(PAGE - 1);
    match kani::any_where(|&a: &u8| a < 3) {
        0 => virt,
        1 => virt & !indices(LARGE_PAGE),
        _ => virt & !indices(LARGE_PAGE << 9),
    }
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

/// Every entry of each table on the walk, but the walk's own, still holds what the harness gave
/// it: the observer its value, and every other entry `background`.
fn unchanged<const N: usize>(
    tables: [&Table; N],
    virt: u64,
    walk: &Built,
    seen: &([usize; N], [u64; N]),
    background: u64,
) -> bool {
    let mut k = 0;
    let mut same = true;
    while k < N {
        if k < walk.n {
            let on = index(virt, 3 - k as u32);
            let mut i = 0;
            while i < ENTRIES {
                if i != on {
                    let given = if i == seen.0[k] {
                        seen.1[k]
                    } else {
                        background
                    };
                    same &= tables[k][i].load(Ordering::Relaxed) == given;
                }
                i += 1;
            }
        }
        k += 1;
    }
    same
}

/// Every link of the built walk, each entry but the last, still holds its value.
fn links_unchanged<const N: usize>(tables: [&Table; N], walk: &Built, virt: u64) -> bool {
    let mut d = 0;
    let mut same = true;
    while d < N {
        if d + 1 < walk.n {
            same &= tables[d][index(virt, 3 - d as u32)].load(Ordering::Relaxed) == walk.entries[d];
        }
        d += 1;
    }
    same
}

/// Whether `virt` is canonical, written out (bits 63:47 all equal).
fn canonical(virt: u64) -> bool {
    let top = (virt as i64) >> 47;
    top == 0 || top == -1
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
        } else if kani::any() {
            Cache::Uncached
        } else {
            Cache::WriteCombining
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

/// H3: `map_large` refuses a frame or an address that is not 2 MiB-aligned, before it takes a table
/// or a read of one can change its answer (the review's R209-3). The memory holds no table, so a
/// read fails, but it has one to hand out, so a table taken is seen (TASKS item 209, as R196-2 gave
/// H10).
#[kani::proof]
fn map_large_refuses_a_misaligned_page() {
    let spare = zero();
    let mut mem: Model<'_, 1> = Model {
        tables: [&spare],
        base: BASE,
        used: 0,
    };
    let mut space = AddressSpace { root: BASE };
    let virt: u64 = kani::any();
    let phys: u64 = kani::any();
    kani::assume(virt % LARGE_PAGE != 0 || phys % LARGE_PAGE != 0);
    let result = space.map_large(&mut mem, virt, phys, any_attributes());
    kani::cover(virt % LARGE_PAGE != 0, "an address not aligned");
    kani::cover(virt % LARGE_PAGE == 0, "a frame not aligned");
    kani::assert(
        result
            == Err(MapError::Misaligned(if virt % LARGE_PAGE != 0 {
                virt
            } else {
                phys
            })),
        "a misaligned large page is refused",
    );
    kani::assert(mem.used == 0, "no table taken");
}

/// H4: `unmap`, over a built walk of any depth, at any address the bound gives.
#[kani::proof]
#[kani::unwind(513)]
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
    };
    let mut space = AddressSpace { root: BASE };
    let result = space.unmap(&mut mem, virt);
    kani::assert(
        unchanged(tables, virt, &walk, &seen, 0),
        "unmap writes no entry off its walk",
    );
    kani::assert(
        links_unchanged(tables, &walk, virt),
        "unmap writes no link on its walk",
    );
    kani::assert(mem.used == n, "unmap takes no table");
    let size = PAGE << (9 * walk.level());
    let want = if !canonical(virt) || !walk.leaf() {
        Err(MapError::NotMapped(virt))
    } else if virt % size != 0 {
        Err(MapError::Misaligned(virt))
    } else {
        Ok(walk.last() & ADDRESS & !(size - 1))
    };
    kani::assert(
        result == want,
        "unmap gives what the walk and the address call for",
    );
    let now = last_now(tables, &walk, virt);
    kani::assert(
        now == if result.is_ok() { 0 } else { walk.last() },
        "unmap clears the leaf, and only when it succeeds",
    );
    kani::cover(result.is_ok() && walk.level() == 0, "a 4 KiB page unmapped");
    kani::cover(result.is_ok() && walk.level() == 1, "a 2 MiB page unmapped");
    kani::cover(result.is_ok() && walk.level() == 2, "a 1 GiB page unmapped");
    kani::cover(result == Err(MapError::NotMapped(virt)), "refused: no leaf");
    kani::cover(
        result == Err(MapError::Misaligned(virt)),
        "refused: not the page's base",
    );
}

/// H5: `protect`, over a built walk of any depth, at any address the bound gives, for any
/// access.
#[kani::proof]
#[kani::unwind(513)]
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
    };
    let mut space = AddressSpace { root: BASE };
    let access = any_access();
    let result = space.protect(&mut mem, virt, access);
    kani::assert(
        unchanged(tables, virt, &walk, &seen, 0),
        "protect writes no entry off its walk",
    );
    kani::assert(
        links_unchanged(tables, &walk, virt),
        "protect writes no link on its walk",
    );
    kani::assert(mem.used == n, "protect takes no table");
    let asked = (walk.last() & !(WRITABLE | NO_EXECUTE)) | rights(access);
    let want = if virt % PAGE != 0 {
        Err(MapError::Misaligned(virt))
    } else if !canonical(virt) || !walk.leaf() {
        Err(MapError::NotMapped(virt))
    } else if walk.level() != 0 {
        Err(MapError::LargePage(virt))
    } else {
        Ok(asked != walk.last())
    };
    kani::assert(
        result == want,
        "protect gives what the walk and the address call for",
    );
    let now = last_now(tables, &walk, virt);
    kani::assert(
        now == if result.is_ok() { asked } else { walk.last() },
        "protect changes only the rights, to those asked",
    );
    kani::cover(result == Ok(true), "rights changed");
    kani::cover(result == Ok(false), "the rights were already those");
    kani::cover(
        result == Err(MapError::Misaligned(virt)),
        "refused: not a page's base",
    );
    kani::cover(result == Err(MapError::NotMapped(virt)), "refused: no leaf");
    let large = result == Err(MapError::LargePage(virt));
    kani::cover(large && walk.level() == 1, "refused: a 2 MiB page");
    kani::cover(large && walk.level() == 2, "refused: a 1 GiB page");
}

/// H7: `map_user` refuses the kernel half before it takes a table or a read of one can change its
/// answer (the review's R209-3). The memory holds no table, so a read fails, but it has one to hand
/// out, so a table taken is seen (TASKS item 209). Since TASKS item 197, `map_at` refuses a user
/// page there too, so `map_user`'s own check is a second line: with it planted away
/// (`map-user-takes-the-kernel-half`), an aligned page is refused the same way, and H7 fails only
/// through the order of the errors, `Misaligned` first (the review's R196-5).
#[kani::proof]
fn map_user_refuses_the_kernel_half() {
    let spare = zero();
    let mut mem: Model<'_, 1> = Model {
        tables: [&spare],
        base: BASE,
        used: 0,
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

/// H9: `TablePool::extend`, for runs of up to two tables at any bases, the first keeping `new`'s
/// preconditions and with any number of its tables handed out (the review's R196-1), with or
/// without a second run added before. It takes the run exactly when the pool has no second run,
/// the base is a frame's address, the run ends by 2^52 (the review's R196-4), and it ends by the
/// first run's start or starts at or after the first run's end. It then holds it as its second
/// run, from its first frame. Otherwise it changes nothing. The first run never changes.
///
/// That every frame of a run taken is below 2^52 is asserted too, though it follows from the
/// first assertion and the end's bound: Kani assumes each assertion once it is checked, so no
/// control can fail on it alone (TASKS item 196's ruling Q6).
#[kani::proof]
#[kani::unwind(3)]
fn extend_takes_exactly_a_run_apart() {
    let a = [const { [const { AtomicU64::new(0) }; ENTRIES] }; 2];
    let b = [const { [const { AtomicU64::new(0) }; ENTRIES] }; 2];
    let c = [const { [const { AtomicU64::new(0) }; ENTRIES] }; 2];
    let first = &a[..kani::any_where(|&n: &usize| n <= 2)];
    let first_base: u64 = kani::any();
    let page = u128::from(PAGE);
    let (fs, fe) = (
        u128::from(first_base),
        u128::from(first_base) + first.len() as u128 * page,
    );
    kani::assume(first_base % PAGE == 0 && fe <= u128::from(PHYSICAL_LIMIT));
    let mut mem = TablePool::new(first, first_base);
    let first_used = kani::any_where(|&u: &usize| u <= first.len());
    mem.first.used = first_used;
    let had: bool = kani::any();
    if had {
        let used = kani::any_where(|&u: &usize| u <= 2);
        mem.more = Some(Run {
            tables: &c[..kani::any_where(|&n: &usize| n <= 2)],
            base: kani::any(),
            used,
        });
    }
    let held = |r: &Run<'_>| (r.tables.as_ptr(), r.tables.len(), r.base, r.used);
    let before = mem.more.as_ref().map(held);
    let tables = &b[..kani::any_where(|&n: &usize| n <= 2)];
    let base: u64 = kani::any();
    let took = mem.extend(tables, base);

    let (s, e) = (
        u128::from(base),
        u128::from(base) + tables.len() as u128 * page,
    );
    let overlaps = s < fe && fs < e;
    let aligned = base % PAGE == 0;
    let fits = e <= u128::from(PHYSICAL_LIMIT);
    let want = !had && aligned && fits && !overlaps;
    kani::assert(
        took == want,
        "extend takes exactly a run apart from the first, frame-aligned, ending by 2^52, once",
    );
    kani::assert(
        held(&mem.first) == (first.as_ptr(), first.len(), first_base, first_used),
        "the first run never changes",
    );
    if took {
        kani::assert(
            mem.more.as_ref().map(held) == Some((tables.as_ptr(), tables.len(), base, 0)),
            "a run taken is the second run, from its first frame",
        );
        kani::assert(
            (0..tables.len()).all(|i| {
                base.checked_add(i as u64 * PAGE)
                    .is_some_and(|a| a < PHYSICAL_LIMIT)
            }),
            "every frame of a run taken is below 2^52",
        );
    } else {
        kani::assert(
            mem.more.as_ref().map(held) == before,
            "a run refused changes nothing",
        );
    }
    kani::cover(
        took && e == u128::from(PHYSICAL_LIMIT),
        "a run that ends at 2^52, taken",
    );
    kani::cover(
        took && (e == fs || fe == s) && !tables.is_empty() && !first.is_empty(),
        "a run beside the first, taken",
    );
    kani::cover(
        !took && had && aligned && fits && !overlaps,
        "a second run already: refused",
    );
    kani::cover(
        !took && !had && !aligned && fits && !overlaps,
        "an unaligned base: refused",
    );
    kani::cover(
        !took && !had && aligned && !fits && !overlaps,
        "past 2^52: refused",
    );
    kani::cover(
        !took && !had && aligned && fits && overlaps,
        "overlapping the first: refused",
    );
}

/// H10: `map` and `map_large` refuse a user page in the kernel half before they take a table or a
/// read of one can change their answer (the review's R209-3). The memory holds no table, so a read
/// fails, but it has one to hand out, so a table taken is seen (the review's R196-2). An address or
/// a frame not aligned to the page is refused as such first, since `map_at` checks those before the
/// half (TASKS item 197).
#[kani::proof]
fn map_refuses_a_user_page_in_the_kernel_half() {
    let spare = [const { AtomicU64::new(0) }; ENTRIES];
    let mut mem: Model<'_, 1> = Model {
        tables: [&spare],
        base: BASE,
        used: 0,
    };
    let mut space = AddressSpace { root: BASE };
    let virt: u64 = kani::any();
    kani::assume(virt >= 1 << 47);
    let phys: u64 = kani::any();
    let attributes = Attributes {
        user: true,
        ..any_attributes()
    };
    let large: bool = kani::any();
    let size = if large { LARGE_PAGE } else { PAGE };
    let result = if large {
        space.map_large(&mut mem, virt, phys, attributes)
    } else {
        space.map(&mut mem, virt, phys, attributes)
    };
    let aligned = virt % size == 0 && phys % size == 0;
    let want = if virt % size != 0 {
        MapError::Misaligned(virt)
    } else if phys % size != 0 {
        MapError::Misaligned(phys)
    } else {
        MapError::NonCanonical(virt)
    };
    kani::cover(
        !large && aligned && canonical(virt),
        "a 4 KiB user page in the kernel half",
    );
    kani::cover(
        large && aligned && canonical(virt),
        "a 2 MiB user page in the kernel half",
    );
    kani::cover(virt % size != 0, "an address not aligned, refused as such");
    kani::cover(
        virt % size == 0 && phys % size != 0,
        "a frame not aligned, refused as such",
    );
    kani::cover(
        aligned && !canonical(virt),
        "a non-canonical address, refused",
    );
    kani::assert(
        result == Err(want),
        "a user page in the kernel half is refused",
    );
    kani::assert(mem.used == 0, "no table taken");
}
