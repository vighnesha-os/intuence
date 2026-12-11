//! A reference model of the processor's 4-level page walk, and the host tests that hold
//! [`AddressSpace::translate`] and the builder against it (TASKS item 156).
//!
//! The model is written from the vendors' manuals, read on 2026-11-28, and not from this
//! crate's code:
//!
//! - **Intel SDM**, order 325384-093 (September 2026), Volume 3A:
//!   - §4.5, canonical addresses;
//!   - §5.5.4 with Tables 5-15 to 5-20: which entry a walk reads, when an entry is used, its
//!     reserved bits, and the address it gives;
//!   - §5.6.1: the rights a walk gives;
//!   - §14.12.3 with Table 14-11: the PAT index.
//! - **AMD APM** Volume 2, 24593 revision 3.46 (October 2026):
//!   - §5.3.1, canonical addresses;
//!   - §5.3.3 to §5.3.5 with Figures 5-20 to 5-23, 5-27 to 5-29, 5-33 and 5-34: the entry
//!     formats;
//!   - §5.4.1: the fields;
//!   - §5.6: page protection.
//!
//! It models what one walk gives in long mode with 4-level paging, CR0.WP = 1 and CR4.PGE = 1,
//! as Intuence Operating System runs. The processor is Intel or AMD, its MAXPHYADDR is `max_phys_bits`, it may
//! have 1 GiB pages or not, and EFER.NXE may be set or clear.
//!
//! It leaves out:
//! - what depends on the access rather than on the walk: the CPL, SMEP, SMAP, protection keys
//!   and shadow stacks;
//! - the accessed and dirty bits;
//! - the caches of translations.
//!
//! **What the tests find.** On the tables this crate builds, `translate` gives exactly what the
//! processor gives. On other tables it parts from the processor, but only in these ways:
//! - it reports the leaf's rights, where a link can narrow them;
//! - it does not check reserved bits, a PML4E's PS among them;
//! - it does not read the PAT bit;
//! - it reports PCD and PWT only as both set or not;
//! - it gives `None` where the walk reaches a table the memory does not hold, where the
//!   processor would read that memory.
//!
//! Two further tests give evidence for the argument that TASKS item 156's Kani proofs rest on:
//! - a walk, and each operation at one address, read only the entries on their own walk, and
//!   write none off it but in the tables they hand out;
//! - the builder links each table once, and two spaces share only the kernel half's tables.

use super::*;

/// The stand-in for core's `try_update` that the proofs of `protect` run, built here so that a
/// host test can hold it against core's.
#[path = "proofs/try_update_once.rs"]
mod try_update_once;

/// Whose rules the model follows where the manuals differ.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Vendor {
    Intel,
    Amd,
}

/// The processor the model walks for.
#[derive(Clone, Copy, Debug)]
struct Processor {
    vendor: Vendor,
    /// MAXPHYADDR, at most 52.
    max_phys_bits: u32,
    /// Whether 1 GiB pages are supported.
    gib_pages: bool,
    /// EFER.NXE.
    nxe: bool,
}

/// Why a walk gives no page. `depth` counts the entries read: 0 is the PML4E, 3 the PTE.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Miss {
    /// Bits 63:47 of the address are not all equal: a #GP, and nothing is read.
    NonCanonical,
    /// The entry read at `depth` has P = 0.
    NotPresent(u8),
    /// The entry read at `depth` has a reserved bit set.
    Reserved(u8),
    /// The entry at `depth` lies in memory the model was not given.
    Unread(u8),
}

/// The page a walk gives.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Page {
    /// The physical address of the byte the linear address names.
    byte: u64,
    /// The page's size.
    bytes: u64,
    /// R/W = 1 in every entry read (with CR0.WP = 1 this binds supervisor writes too).
    write: bool,
    /// U/S = 1 in every entry read.
    user: bool,
    /// No entry read has XD = 1 while EFER.NXE = 1.
    fetch: bool,
    /// The leaf's G bit.
    global: bool,
    /// The PAT entry the leaf selects, 0 to 7: its PAT bit, PCD and PWT.
    pat: u8,
}

const fn bit(n: u32) -> u64 {
    1 << n
}

/// Bits `high` down to `low`, inclusive.
const fn bits(high: u32, low: u32) -> u64 {
    (u64::MAX >> (63 - high)) & !(bit(low) - 1)
}

/// Walks `linear` from the PML4 at `cr3` for `cpu`, reading each 8-byte entry by its physical
/// address with `read`.
fn walk(
    cpu: Processor,
    read: impl Fn(u64) -> Option<u64>,
    cr3: u64,
    linear: u64,
) -> Result<Page, Miss> {
    // Bits 63:47 copy bit 47 (SDM §4.5; APM §5.3.1).
    let top = linear >> 47;
    if top != 0 && top != bits(16, 0) {
        return Err(Miss::NonCanonical);
    }
    // Physical address bits M-1:12 of an entry or of CR3.
    let frame_bits = bits(cpu.max_phys_bits - 1, 12);
    // Bits 51:M are reserved in every entry; none when M is 52.
    let above_max = if cpu.max_phys_bits >= 52 {
        0
    } else {
        bits(51, cpu.max_phys_bits)
    };
    let mut table = cr3 & frame_bits;
    let (mut write, mut user, mut fetch) = (true, true, true);
    for depth in 0..4u8 {
        // Bits 47:39, 38:30, 29:21 and 20:12 of the address select the entry.
        let shift = 39 - 9 * u32::from(depth);
        let at = table | (((linear >> shift) & 0x1FF) << 3);
        let entry = read(at).ok_or(Miss::Unread(depth))?;
        // An entry with P = 0 is not used, whatever its other bits.
        if entry & bit(0) == 0 {
            return Err(Miss::NotPresent(depth));
        }
        let mut reserved = entry & above_max;
        // With EFER.NXE = 0, bit 63 is reserved (APM §5.4.1, "No Execute (NX) Bit").
        if !cpu.nxe {
            reserved |= entry & bit(63);
        }
        let large = entry & bit(7) != 0;
        let leaf = match depth {
            // PML4E: bit 7 is reserved (Table 5-15); AMD makes bit 8 must-be-zero too
            // (Figure 5-20), where Intel ignores it.
            0 => {
                reserved |= entry & bit(7);
                if cpu.vendor == Vendor::Amd {
                    reserved |= entry & bit(8);
                }
                false
            }
            // PDPTE: PS = 1 maps a 1 GiB page, whose bits 29:13 are reserved (Table 5-16;
            // Figure 5-34). Without 1 GiB pages, PS itself is reserved.
            1 if large => {
                reserved |= if cpu.gib_pages {
                    entry & bits(29, 13)
                } else {
                    bit(7)
                };
                true
            }
            // PDE: PS = 1 maps a 2 MiB page, whose bits 20:13 are reserved (Table 5-18;
            // Figure 5-29).
            2 if large => {
                reserved |= entry & bits(20, 13);
                true
            }
            3 => true,
            _ => false,
        };
        if reserved != 0 {
            return Err(Miss::Reserved(depth));
        }
        // Each entry read can only take rights away (§5.6.1; APM §5.6).
        write &= entry & bit(1) != 0;
        user &= entry & bit(2) != 0;
        fetch &= !(cpu.nxe && entry & bit(63) != 0);
        if leaf {
            let bytes = PAGE << (9 * (3 - u32::from(depth)));
            // The PAT bit is bit 7 of a PTE and bit 12 of a larger leaf (§14.12.3).
            let pat_bit = if depth == 3 { bit(7) } else { bit(12) };
            let pat = (u8::from(entry & pat_bit != 0) << 2)
                | (u8::from(entry & bit(4) != 0) << 1)
                | u8::from(entry & bit(3) != 0);
            return Ok(Page {
                byte: (entry & frame_bits & !(bytes - 1)) | (linear & (bytes - 1)),
                bytes,
                write,
                user,
                fetch,
                // G applies with CR4.PGE = 1 (Tables 5-16, 5-18, 5-20).
                global: entry & bit(8) != 0,
                pat,
            });
        }
        table = entry & frame_bits;
    }
    unreachable!("depth 3 is always a leaf")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::{HashMap, HashSet};

    const INTEL_52: Processor = Processor {
        vendor: Vendor::Intel,
        max_phys_bits: 52,
        gib_pages: true,
        nxe: true,
    };
    const INTEL_46: Processor = Processor {
        vendor: Vendor::Intel,
        max_phys_bits: 46,
        gib_pages: true,
        nxe: true,
    };
    const AMD_52: Processor = Processor {
        vendor: Vendor::Amd,
        max_phys_bits: 52,
        gib_pages: true,
        nxe: true,
    };
    const AMD_48: Processor = Processor {
        vendor: Vendor::Amd,
        max_phys_bits: 48,
        gib_pages: true,
        nxe: true,
    };
    /// Processors in the system's scope, for the builder's tables.
    const INTUENCE: [Processor; 4] = [INTEL_52, INTEL_46, AMD_52, AMD_48];

    const BASE: u64 = 0x100_0000;

    struct Rng(u64);

    impl Rng {
        fn next(&mut self) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            self.0
        }
        fn below(&mut self, n: u64) -> u64 {
            self.next() % n
        }
        fn chance(&mut self, percent: u64) -> bool {
            self.below(100) < percent
        }
    }

    fn arena(tables: usize) -> Vec<Table> {
        (0..tables)
            .map(|_| core::array::from_fn(|_| AtomicU64::new(0)))
            .collect()
    }

    /// A copy of `tables`, entry for entry.
    fn copy(tables: &[Table]) -> Vec<Table> {
        tables
            .iter()
            .map(|t| core::array::from_fn(|i| AtomicU64::new(t[i].load(Ordering::Relaxed))))
            .collect()
    }

    /// A pool over `tables` that has handed out the first `used`.
    fn pool(tables: &[Table], used: usize) -> TablePool<'_> {
        TablePool {
            first: Run {
                tables,
                base: BASE,
                used,
            },
            more: None,
        }
    }

    /// Reads an entry by its physical address, from the tables `mem` holds.
    fn reader<'a>(mem: &'a TablePool<'a>) -> impl Fn(u64) -> Option<u64> + 'a {
        move |at| {
            let table = mem.table(at & !(PAGE - 1))?;
            Some(table[((at % PAGE) / 8) as usize].load(Ordering::Relaxed))
        }
    }

    /// The walk of `linear` through hand-made entries: entry `d` lies in table `d` at the index
    /// `linear` selects there, and `link(d)` points at table `d + 1`.
    fn one_walk(cpu: Processor, entries: [u64; 4], linear: u64) -> Result<Page, Miss> {
        let tables = arena(4);
        let mem = pool(&tables, 4);
        for (depth, value) in entries.iter().enumerate() {
            let shift = 39 - 9 * depth as u32;
            tables[depth][((linear >> shift) & 0x1FF) as usize].store(*value, Ordering::Relaxed);
        }
        walk(cpu, reader(&mem), BASE, linear)
    }

    fn link(depth: u64) -> u64 {
        (BASE + (depth + 1) * PAGE) | 0b111
    }

    #[test]
    fn the_model_follows_the_manuals() {
        let v = 0x0000_1234_5678_9ABC_u64;
        let pte = 0x0000_0000_ABCD_E000 | 0b111;
        let page = one_walk(INTEL_52, [link(0), link(1), link(2), pte], v).unwrap();
        assert_eq!(page.byte, 0xABCD_E000 | (v & 0xFFF));
        assert_eq!(
            (page.bytes, page.write, page.user, page.fetch),
            (PAGE, true, true, true)
        );
        // Rights are the AND of every entry read (§5.6.1).
        let page = one_walk(INTEL_52, [link(0), link(1) & !bit(1), link(2), pte], v).unwrap();
        assert!(!page.write && page.user);
        let page = one_walk(INTEL_52, [link(0) | bit(63), link(1), link(2), pte], v).unwrap();
        assert!(!page.fetch);
        let page = one_walk(INTEL_52, [link(0), link(1), link(2) & !bit(2), pte], v).unwrap();
        assert!(!page.user);
        // A PML4E's bit 7 is reserved (Table 5-15; Figure 5-20).
        assert_eq!(
            one_walk(INTEL_52, [link(0) | bit(7), link(1), link(2), pte], v),
            Err(Miss::Reserved(0))
        );
        // Bit 8 of a PML4E: Intel ignores it, AMD must have it zero.
        assert!(one_walk(INTEL_52, [link(0) | bit(8), link(1), link(2), pte], v).is_ok());
        assert_eq!(
            one_walk(AMD_52, [link(0) | bit(8), link(1), link(2), pte], v),
            Err(Miss::Reserved(0))
        );
        // Bits 51:M.
        assert_eq!(
            one_walk(INTEL_46, [link(0), link(1), link(2), pte | bit(46)], v),
            Err(Miss::Reserved(3))
        );
        assert!(one_walk(INTEL_52, [link(0), link(1), link(2), pte | bit(46)], v).is_ok());
        // XD is reserved with EFER.NXE = 0.
        let no_nx = Processor {
            nxe: false,
            ..INTEL_52
        };
        assert_eq!(
            one_walk(no_nx, [link(0), link(1), link(2), pte | bit(63)], v),
            Err(Miss::Reserved(3))
        );
        // A 2 MiB leaf: bits 20:13 reserved, the PAT bit at 12, the address bits 51:21.
        let pde = 0x0000_0000_4060_0000 | bit(7) | 0b11;
        let page = one_walk(INTEL_52, [link(0), link(1), pde, 0], v).unwrap();
        assert_eq!(
            (page.byte, page.bytes, page.pat),
            (0x4060_0000 | (v & 0x1F_FFFF), PAGE << 9, 0)
        );
        let page = one_walk(INTEL_52, [link(0), link(1), pde | bit(12) | bit(3), 0], v).unwrap();
        assert_eq!(page.pat, 0b101);
        assert_eq!(
            one_walk(INTEL_52, [link(0), link(1), pde | bit(13), 0], v),
            Err(Miss::Reserved(2))
        );
        // A 1 GiB leaf: bits 29:13 reserved; PS reserved without 1 GiB pages.
        let pdpte = 0x0000_0000_C000_0000 | bit(7) | 0b11;
        let page = one_walk(AMD_52, [link(0), pdpte, 0, 0], v).unwrap();
        assert_eq!(
            (page.byte, page.bytes),
            (0xC000_0000 | (v & 0x3FFF_FFFF), PAGE << 18)
        );
        assert_eq!(
            one_walk(AMD_52, [link(0), pdpte | bit(20), 0, 0], v),
            Err(Miss::Reserved(1))
        );
        let no_gib = Processor {
            gib_pages: false,
            ..AMD_52
        };
        assert_eq!(
            one_walk(no_gib, [link(0), pdpte, 0, 0], v),
            Err(Miss::Reserved(1))
        );
        // A 4 KiB leaf's PAT bit is bit 7; G is bit 8.
        let page = one_walk(
            INTEL_52,
            [link(0), link(1), link(2), pte | bit(7) | bit(8) | bit(4)],
            v,
        )
        .unwrap();
        assert_eq!((page.pat, page.global), (0b110, true));
        // Not present wins over reserved bits; a non-canonical address reads nothing.
        assert_eq!(
            one_walk(
                INTEL_46,
                [link(0), link(1), (link(2) | bit(50)) & !1, pte],
                v
            ),
            Err(Miss::NotPresent(2))
        );
        assert_eq!(
            one_walk(INTEL_52, [link(0), link(1), link(2), pte], v | bit(47)),
            Err(Miss::NonCanonical)
        );
    }

    /// `translate` and the processor agree on this walk.
    fn same(t: Option<Translation>, pat: Option<u8>, w: Result<Page, Miss>) -> bool {
        match (t, w) {
            (None, Err(Miss::NonCanonical | Miss::NotPresent(_))) => pat.is_none(),
            (Some(t), Ok(p)) => {
                t.phys == p.byte
                    && t.size == p.bytes
                    && t.writable == p.write
                    && t.user == p.user
                    && t.executable == p.fetch
                    && t.global == p.global
                    && (p.pat == 0 || p.pat == 1 || p.pat == 3)
                    && t.uncached == (p.pat == 3)
                    && pat == Some(p.pat)
            }
            _ => false,
        }
    }

    fn any_attributes(rng: &mut Rng) -> Attributes {
        Attributes {
            access: [Access::Read, Access::ReadWrite, Access::ReadExecute][rng.below(3) as usize],
            user: false,
            global: rng.chance(50),
            cache: if rng.chance(20) {
                Cache::Uncached
            } else if rng.chance(10) {
                Cache::WriteCombining
            } else {
                Cache::WriteBack
            },
        }
    }

    /// An address in a small window of the lower or the upper half, so that the operations of
    /// one sequence meet one another's tables.
    fn any_virt(rng: &mut Rng, upper: bool) -> u64 {
        let window = (rng.below(1 << 24) << 12) | (rng.below(4) << 39);
        if upper {
            0xFFFF_8000_0000_0000 | window
        } else {
            window
        }
    }

    /// A builder operation at `virt`, of a kind `rng` chooses: any kind, or with `alone`
    /// only those that walk `virt` alone (not `map_range` or `prepare_user`, which walk the
    /// pages after it too). Frames stay below 2^46, the least MAXPHYADDR the tests model (see
    /// the test of that precondition).
    fn operate(
        rng: &mut Rng,
        space: &mut AddressSpace,
        mem: &mut TablePool<'_>,
        virt: u64,
        upper: bool,
        alone: bool,
    ) -> Result<u64, MapError> {
        let phys = rng.below(1 << 34) << 12;
        let attributes = any_attributes(rng);
        let large = |a: u64| a & !(LARGE_PAGE - 1);
        let kind = match rng.below(9) {
            4 | 8 if alone => 9,
            kind => kind,
        };
        match kind {
            0 | 1 => space.map(mem, virt, phys, attributes).map(|()| 0),
            2 => space
                .map_large(mem, large(virt), large(phys), attributes)
                .map(|()| 0),
            3 if !upper => space
                .map_user(mem, virt, phys, attributes.access)
                .map(|()| 0),
            4 => space
                .map_range(mem, virt, phys, rng.below(4) * PAGE, attributes)
                .map(|(s, l)| s + l),
            5 => space.split_large(mem, virt).map(|()| 0),
            6 => space.protect(mem, virt, attributes.access).map(u64::from),
            7 => space.unmap(mem, virt),
            8 if !upper => space
                .prepare_user(mem, virt, 1 + rng.below(3))
                .map(u64::from),
            _ => space
                .reserve_tables(mem, large(virt), LARGE_PAGE)
                .map(u64::from),
        }
    }

    /// A kernel space and a process space built by random operations in `tables`; with
    /// `share`, the kernel half is reserved and copied into the process's. Returns the pool,
    /// the two spaces and every address an operation named.
    fn build<'a>(
        rng: &mut Rng,
        tables: &'a [Table],
        operations: usize,
        share: bool,
    ) -> (TablePool<'a>, AddressSpace, AddressSpace, Vec<u64>) {
        let mut mem = TablePool::new(tables, BASE);
        let mut kernel = AddressSpace::new(&mut mem).unwrap();
        let mut process = AddressSpace::new(&mut mem).unwrap();
        if share {
            kernel.reserve_upper_half(&mut mem).unwrap();
        }
        let mut touched = Vec::new();
        for _ in 0..operations {
            let upper = rng.chance(50);
            let virt = any_virt(rng, upper);
            let space = if !upper && rng.chance(50) {
                &mut process
            } else {
                &mut kernel
            };
            let _ = operate(rng, space, &mut mem, virt, upper, false);
            touched.push(virt);
        }
        if share {
            let half = kernel.upper_half(&mem).unwrap();
            process.set_upper_half(&mem, &half).unwrap();
        }
        (mem, kernel, process, touched)
    }

    #[test]
    fn the_builders_tables_walk_as_the_processor_walks_them() {
        let mut rng = Rng(0x2545_F491_4F6C_DD1D);
        let mut checked = 0u64;
        let mut leaves = [0u64; 3];
        for _ in 0..300 {
            let tables = arena(400);
            let share = rng.chance(50);
            let (mem, kernel, process, touched) = build(&mut rng, &tables, 40, share);
            let mut probes = touched.clone();
            for v in &touched {
                probes.extend([v + 0x7FF, v ^ (LARGE_PAGE / 2), v.wrapping_add(PAGE)]);
            }
            for _ in 0..40 {
                probes.push(rng.next());
            }
            for space in [&kernel, &process] {
                for &v in &probes {
                    let t = space.translate(&mem, v);
                    let pat = space.pat_entry(&mem, v);
                    if let Some(t) = t {
                        leaves[(t.size.trailing_zeros() / 9 - 1) as usize] += 1;
                    }
                    for cpu in INTUENCE {
                        let w = walk(cpu, reader(&mem), space.root(), v);
                        assert!(
                            same(t, pat, w),
                            "{cpu:?} at {v:#x}: translate {t:?}, PAT entry {pat:?}, walk {w:?}"
                        );
                        checked += 1;
                    }
                }
            }
        }
        // Not vacuous: 4 KiB and 2 MiB leaves were met (the builder makes no 1 GiB leaf).
        assert!(leaves[0] > 1000 && leaves[1] > 1000, "{leaves:?}");
        assert!(checked > 400_000, "{checked}");
    }

    #[test]
    fn a_frame_beyond_max_phys_bits_is_the_callers_to_avoid() {
        // `map` accepts any frame below 2^52. On a processor with a smaller MAXPHYADDR the
        // walk stops at a reserved bit there, so the callers map only frames the firmware
        // reported.
        let tables = arena(8);
        let mut mem = TablePool::new(&tables, BASE);
        let mut space = AddressSpace::new(&mut mem).unwrap();
        space
            .map(&mut mem, 0x1000, 1 << 46, Attributes::kernel(Access::Read))
            .unwrap();
        assert!(space.translate(&mem, 0x1000).is_some());
        assert_eq!(
            walk(INTEL_46, reader(&mem), space.root(), 0x1000),
            Err(Miss::Reserved(3))
        );
        assert!(walk(INTEL_52, reader(&mem), space.root(), 0x1000).is_ok());
    }

    /// Where `translate` and the processor may part on tables nobody built with this crate.
    #[derive(Debug, Default)]
    struct Parted {
        /// A link that takes a right away the leaf grants: `translate` reports the leaf's.
        narrowed: u64,
        /// A reserved bit the walk stops at, by kind: bits 51:M, a PML4E's bit 7 (or AMD's bit
        /// 8), a large leaf's reserved bits, PS in a PDPTE without 1 GiB pages, XD without NXE.
        reserved: [u64; 5],
        /// The PAT bit, which `translate` does not read.
        pat: u64,
        /// PCD and PWT not equal (PAT entries 1, 2, 5 and 6): `translate` reports only whether
        /// both are set.
        memory_type: u64,
        /// A link to memory the pool does not hold: `translate` says `None`.
        unread: u64,
    }

    /// Which kind of reserved bit stopped the walk at entry `e`, read at `depth`.
    fn reserved_kind(cpu: Processor, e: u64, depth: u8) -> usize {
        let m = cpu.max_phys_bits;
        let pml4_bits = if cpu.vendor == Vendor::Amd {
            bit(8) | bit(7)
        } else {
            bit(7)
        };
        if m < 52 && e & bits(51, m) != 0 {
            0
        } else if !cpu.nxe && e & bit(63) != 0 {
            4
        } else if depth == 0 && e & pml4_bits != 0 {
            1
        } else if depth == 1 && !cpu.gib_pages {
            3
        } else {
            assert!(
                matches!(depth, 1 | 2) && e & bit(7) != 0,
                "{e:#x} at {depth}"
            );
            2
        }
    }

    /// The entry at `depth` on the walk of `v`, which the walk read before it stopped.
    fn entry_at(mem: &TablePool<'_>, root: u64, v: u64, depth: u8) -> u64 {
        let mut table = root;
        let mut e = 0;
        for d in 0..=depth {
            let shift = 39 - 9 * u32::from(d);
            e = mem.table(table).unwrap()[((v >> shift) & 0x1FF) as usize].load(Ordering::Relaxed);
            table = e & ADDRESS;
        }
        e
    }

    #[test]
    fn on_any_tables_translate_parts_from_the_processor_only_where_named() {
        let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
        let mut parted = Parted::default();
        let mut agreed = 0u64;
        let no_gib_no_nx = Processor {
            gib_pages: false,
            nxe: false,
            ..INTEL_46
        };
        let cpus = [INTEL_52, INTEL_46, AMD_52, AMD_48, no_gib_no_nx];
        for _ in 0..200 {
            let tables = arena(8);
            let mem = pool(&tables, 8);
            for table in &tables {
                for entry in table {
                    let mut e = match rng.below(10) {
                        // A link to one of the eight tables, or just past them.
                        0..=4 => (BASE + rng.below(9) * PAGE) | 1,
                        // A frame.
                        5..=7 => (rng.below(1 << 40) << 12) | 1,
                        _ => rng.next() & !1,
                    };
                    // R/W, U/S, PWT, PCD, PS and G at random.
                    e |= rng.next() & 0x19E;
                    if rng.chance(30) {
                        e |= bit(63);
                    }
                    if rng.chance(15) {
                        e |= bit(46 + rng.below(6) as u32);
                    }
                    if rng.chance(15) {
                        e |= bit(12 + rng.below(18) as u32);
                    }
                    entry.store(e, Ordering::Relaxed);
                }
            }
            let space = AddressSpace {
                root: BASE + rng.below(8) * PAGE,
            };
            for _ in 0..400 {
                let v = match rng.below(4) {
                    0 => rng.next(),
                    1 => rng.next() | 0xFFFF_8000_0000_0000,
                    _ => rng.next() & 0x0000_7FFF_FFFF_FFFF,
                };
                let t = space.translate(&mem, v);
                let pat = space.pat_entry(&mem, v);
                for cpu in cpus {
                    let w = walk(cpu, reader(&mem), space.root(), v);
                    if same(t, pat, w) {
                        agreed += 1;
                        continue;
                    }
                    match (t, w) {
                        (_, Err(Miss::Reserved(d))) => {
                            let e = entry_at(&mem, space.root(), v, d);
                            parted.reserved[reserved_kind(cpu, e, d)] += 1;
                        }
                        (None, Err(Miss::Unread(_))) => parted.unread += 1,
                        (Some(t), Ok(p)) => {
                            // Same page. `translate` may grant what a link took away, and reads
                            // PCD and PWT without the PAT bit. Nothing else may differ.
                            assert!(
                                t.phys == p.byte && t.size == p.bytes && t.global == p.global,
                                "{t:?} {p:?}"
                            );
                            assert!(
                                t.writable >= p.write
                                    && t.user >= p.user
                                    && t.executable >= p.fetch,
                                "{t:?} {p:?}"
                            );
                            assert_eq!(t.uncached, p.pat & 3 == 3, "{t:?} {p:?}");
                            assert_eq!(pat, Some(p.pat), "{t:?} {p:?}");
                            if (t.writable, t.user, t.executable) != (p.write, p.user, p.fetch) {
                                parted.narrowed += 1;
                            }
                            if p.pat & 4 != 0 {
                                parted.pat += 1;
                            }
                            if (p.pat & 1) != ((p.pat >> 1) & 1) {
                                parted.memory_type += 1;
                            }
                        }
                        _ => panic!("{cpu:?} at {v:#x}: translate {t:?}, walk {w:?}"),
                    }
                }
            }
        }
        // Each named difference was met, so the comparison is not vacuous.
        assert!(
            parted.narrowed > 0 && parted.pat > 0 && parted.memory_type > 0 && parted.unread > 0,
            "{parted:?}"
        );
        assert!(parted.reserved.iter().all(|&n| n > 0), "{parted:?}");
        assert!(agreed > 10_000, "{agreed}");
    }

    /// The entries a walk of `v` from `root` reads, as (table index in the pool, entry index).
    fn read_set(mem: &TablePool<'_>, root: u64, v: u64) -> Vec<(usize, usize)> {
        let mut set = Vec::new();
        if !is_canonical(v) {
            return set;
        }
        let mut table = root;
        for level in (0..=3u32).rev() {
            let Some(t) = mem.table(table) else {
                break;
            };
            let i = index(v, level);
            set.push((((table - BASE) / PAGE) as usize, i));
            let e = t[i].load(Ordering::Relaxed);
            if e & PRESENT == 0 || level == 0 || (level <= 2 && e & LARGE != 0) {
                break;
            }
            table = e & ADDRESS;
        }
        set
    }

    #[test]
    fn a_walk_and_each_operation_read_only_their_own_walk() {
        // The argument item 156's Kani proofs rest on: `translate`, and each operation at one
        // address (`map`, `map_large`, `map_user`, `split_large`, `protect`, `unmap`, and
        // `reserve_tables` for one 2 MiB step, but not `map_range` or `prepare_user`), read only
        // the entries on the walk of that address. Every other entry, of every table the pool
        // holds or will hand out, is given a random value in a copy; the two must agree. And in
        // each copy, every entry off the walk keeps its value, but in the tables the operation
        // hands out: so no read off the walk decides a write off it either.
        let mut rng = Rng(0x5851_F42D_4C95_7F2D);
        let mut wrote = 0u64;
        for _ in 0..60 {
            let clean = arena(120);
            let (mem, kernel, process, touched) = build(&mut rng, &clean, 30, false);
            let used = mem.used();
            for &v in touched.iter().take(12) {
                let upper = v >> 63 != 0;
                let root = if upper || rng.chance(50) {
                    kernel.root()
                } else {
                    process.root()
                };
                let walked = read_set(&mem, root, v);
                let (a, b) = (copy(&clean), copy(&clean));
                for (t, table) in b.iter().enumerate() {
                    for (i, entry) in table.iter().enumerate() {
                        if !walked.contains(&(t, i)) {
                            entry.store(rng.next(), Ordering::Relaxed);
                        }
                    }
                }
                let (before_a, before_b) = (copy(&a), copy(&b));
                let (mut mem_a, mut mem_b) = (pool(&a, used), pool(&b, used));
                let (mut space_a, mut space_b) = (AddressSpace { root }, AddressSpace { root });
                assert_eq!(
                    space_a.translate(&mem_a, v),
                    space_b.translate(&mem_b, v),
                    "translate at {v:#x}"
                );
                let seed = rng.next();
                let result_a = operate(&mut Rng(seed), &mut space_a, &mut mem_a, v, upper, true);
                let result_b = operate(&mut Rng(seed), &mut space_b, &mut mem_b, v, upper, true);
                assert_eq!(result_a, result_b, "an operation at {v:#x}");
                assert_eq!(mem_a.used(), mem_b.used(), "tables handed out at {v:#x}");
                for (t, i) in read_set(&mem_a, root, v) {
                    assert_eq!(
                        a[t][i].load(Ordering::Relaxed),
                        b[t][i].load(Ordering::Relaxed),
                        "entry {i} of table {t} after an operation at {v:#x}"
                    );
                }
                for (t, (new_a, new_b)) in
                    a.iter().zip(&b).enumerate().take(mem_a.used()).skip(used)
                {
                    for (i, (x, y)) in new_a.iter().zip(new_b).enumerate() {
                        assert_eq!(
                            x.load(Ordering::Relaxed),
                            y.load(Ordering::Relaxed),
                            "entry {i} of new table {t} at {v:#x}"
                        );
                    }
                }
                assert_eq!(
                    space_a.translate(&mem_a, v),
                    space_b.translate(&mem_b, v),
                    "translate after an operation at {v:#x}"
                );
                let handed = used..mem_a.used();
                for (now, before) in [(&a, &before_a), (&b, &before_b)] {
                    for (t, (table, then)) in now.iter().zip(before).enumerate() {
                        if handed.contains(&t) {
                            continue;
                        }
                        for (i, (x, y)) in table.iter().zip(then).enumerate() {
                            if !walked.contains(&(t, i)) {
                                assert_eq!(
                                    x.load(Ordering::Relaxed),
                                    y.load(Ordering::Relaxed),
                                    "entry {i} of table {t}, off the walk, after an operation at {v:#x}"
                                );
                            }
                        }
                    }
                }
                if walked.iter().any(|&(t, i)| {
                    a[t][i].load(Ordering::Relaxed) != before_a[t][i].load(Ordering::Relaxed)
                }) {
                    wrote += 1;
                }
            }
        }
        // Not vacuous: operations wrote on their walk.
        assert!(wrote > 100, "{wrote}");
    }

    /// The proofs' one-step `try_update` gives what core's gives, and leaves the same value, for
    /// closures that give `Some` and closures that give `None` (TASKS item 156's ruling on H5).
    #[test]
    fn the_one_step_try_update_matches_cores() {
        let mut rng = Rng(0xA076_1D64_78BD_642F);
        let mut branches = [0u32; 2];
        for _ in 0..10_000 {
            let (start, key, mask) = (rng.next(), rng.next(), rng.next());
            let f = |v: u64| {
                if (v ^ key) & 1 == 0 {
                    Some(v ^ mask)
                } else {
                    None
                }
            };
            let (core_atomic, ours) = (AtomicU64::new(start), AtomicU64::new(start));
            let theirs = core_atomic.try_update(Ordering::Relaxed, Ordering::Relaxed, f);
            let mine = super::try_update_once::try_update_once(
                &ours,
                Ordering::Relaxed,
                Ordering::Relaxed,
                f,
            );
            assert_eq!(theirs, mine, "from {start:#x}");
            assert_eq!(
                core_atomic.load(Ordering::Relaxed),
                ours.load(Ordering::Relaxed),
                "from {start:#x}"
            );
            branches[usize::from(theirs.is_err())] += 1;
        }
        assert!(branches.iter().all(|&n| n > 1000), "{branches:?}");
    }

    /// Counts, for each table frame, how many links in the space from `root` point at it, and
    /// gives the tables reached through the lower half's PML4 entries, 0 to 255.
    fn links_into(mem: &TablePool<'_>, root: u64, counts: &mut HashMap<u64, u32>) -> HashSet<u64> {
        fn below(
            mem: &TablePool<'_>,
            table: u64,
            level: u32,
            counts: &mut HashMap<u64, u32>,
            reached: &mut HashSet<u64>,
        ) {
            let Some(t) = mem.table(table) else {
                return;
            };
            for entry in t {
                let e = entry.load(Ordering::Relaxed);
                if e & PRESENT == 0 || level == 0 || (level <= 2 && e & LARGE != 0) {
                    continue;
                }
                *counts.entry(e & ADDRESS).or_insert(0) += 1;
                reached.insert(e & ADDRESS);
                below(mem, e & ADDRESS, level - 1, counts, reached);
            }
        }
        let mut lower = HashSet::new();
        let Some(pml4) = mem.table(root) else {
            return lower;
        };
        for (i, entry) in pml4.iter().enumerate() {
            let e = entry.load(Ordering::Relaxed);
            if e & PRESENT == 0 {
                continue;
            }
            *counts.entry(e & ADDRESS).or_insert(0) += 1;
            let mut reached = HashSet::from([e & ADDRESS]);
            below(mem, e & ADDRESS, 2, counts, &mut reached);
            if i < ENTRIES / 2 {
                lower.extend(reached);
            }
        }
        lower
    }

    #[test]
    fn the_builder_links_each_table_once() {
        // The other premise of item 156's argument: within an address space, no table is
        // linked twice, and none links back to a root. Every table the pool handed out but
        // the two roots is linked somewhere. The two spaces share only the kernel half's
        // tables: none that one reaches through its lower half is reached from the other.
        let mut rng = Rng(0xD1B5_4A32_D192_ED03);
        let (mut linked_tables, mut shared) = (0u64, 0u64);
        for _ in 0..100 {
            let tables = arena(400);
            let share = rng.chance(50);
            let (mem, kernel, process, _) = build(&mut rng, &tables, 40, share);
            let roots = [kernel.root(), process.root()];
            let mut everywhere = HashMap::new();
            let mut spaces = Vec::new();
            for root in roots {
                let mut counts = HashMap::new();
                let lower = links_into(&mem, root, &mut counts);
                for (&table, &n) in &counts {
                    assert_eq!(n, 1, "table {table:#x} linked {n} times from {root:#x}");
                    assert!(!roots.contains(&table), "a link to a root at {table:#x}");
                    assert!(mem.table(table).is_some(), "a link to {table:#x}, not held");
                }
                spaces.push((lower, counts.keys().copied().collect::<HashSet<u64>>()));
                everywhere.extend(counts);
            }
            let [(lower_k, all_k), (lower_p, all_p)] = [&spaces[0], &spaces[1]];
            assert!(
                lower_k.is_disjoint(all_p) && lower_p.is_disjoint(all_k),
                "a lower-half table shared between the two spaces"
            );
            shared += all_k.intersection(all_p).count() as u64;
            assert_eq!(
                everywhere.len(),
                mem.used() - 2,
                "every table but the roots is linked"
            );
            linked_tables += everywhere.len() as u64;
        }
        assert!(linked_tables > 10_000, "{linked_tables}");
        // Not vacuous: the spaces that share the kernel half share its tables.
        assert!(shared > 1000, "{shared}");
    }
}
