//! The memory type of a physical range (TASKS item 274, W5): what the firmware's MTRRs give it,
//! and what that becomes with the PAT entry a mapping selects. Plain data and functions, tested
//! on the host; `cpu::read_mtrrs` reads the registers.
//!
//! Sources, read on 2026-12-06 at their newest revisions:
//! - Intel SDM 325384-093US (September 2026), Vol. 3A: §14.11.1 and §14.11.2 (the registers),
//!   §14.11.4.1 (which type wins where ranges overlap), §14.12.2 (the encodings) and §14.5.2.2,
//!   Table 14-7 (an MTRR type with a PAT type).
//! - AMD APM Vol. 2 r3.46 (October 2026): §7.7 (the registers and overlaps), §7.9.1 (the fixed
//!   ranges' extended type bits) and §7.8.5, Table 7-11 (a PAT type with an MTRR type).
//!
//! Under a hypervisor the MTRRs a guest reads are the hypervisor's, and may not be what decides
//! the type: nothing here says what hardware does.
#![forbid(unsafe_code)]

use core::fmt;

use crate::cpuident::Maker;

/// A memory type, as the MTRRs and the PAT encode it (SDM §14.12.2, Table 14-10).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MemType {
    /// 00h: uncacheable.
    Uc,
    /// 01h: write-combining.
    Wc,
    /// 04h: write-through.
    Wt,
    /// 05h: write-protected.
    Wp,
    /// 06h: write-back.
    Wb,
    /// 07h: uncached, which an MTRR's WC can override. A PAT type only.
    UcMinus,
}

impl MemType {
    /// The type a PAT field holds; `None` for a reserved encoding.
    #[must_use]
    pub const fn from_pat(code: u64) -> Option<Self> {
        match code {
            7 => Some(Self::UcMinus),
            c => Self::from_mtrr(c),
        }
    }

    /// The type an MTRR's type field holds; `None` for a reserved encoding (07h is a PAT type
    /// only).
    #[must_use]
    pub const fn from_mtrr(code: u64) -> Option<Self> {
        match code {
            0 => Some(Self::Uc),
            1 => Some(Self::Wc),
            4 => Some(Self::Wt),
            5 => Some(Self::Wp),
            6 => Some(Self::Wb),
            _ => None,
        }
    }

    /// Its name in the boot log.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Uc => "uncached",
            Self::Wc => "write-combining",
            Self::Wt => "write-through",
            Self::Wp => "write-protected",
            Self::Wb => "write-back",
            Self::UcMinus => "uncached (UC-)",
        }
    }

    /// Its encoding in a PAT entry or an MTRR (SDM §14.12.2, Table 14-10).
    #[must_use]
    pub const fn code(self) -> u64 {
        match self {
            Self::Uc => 0,
            Self::Wc => 1,
            Self::Wt => 4,
            Self::Wp => 5,
            Self::Wb => 6,
            Self::UcMinus => 7,
        }
    }
}

/// The PAT entries the kernel's page tables select, each with the type it must hold
/// (`intuence_paging::Cache`; ADR-0021 Amendment 1, the PAT rule): entry 0 write-back, entry 1
/// write-combining and entry 3 uncached. Entries 0 and 3 are the architectural reset values
/// (SDM §14.12.4, Table 14-12), which the kernel keeps; entry 1 is the kernel's.
pub const KERNEL_ENTRIES: [(u32, MemType); 3] =
    [(0, MemType::Wb), (1, MemType::Wc), (3, MemType::Uc)];

/// The byte PAT entry `entry` (0 to 7) of `pat` holds (SDM §14.12.2: entry `n` is bits `8n` to
/// `8n + 7`, its type in the low three and the rest reserved).
#[must_use]
pub const fn pat_code(pat: u64, entry: u32) -> u64 {
    (pat >> (8 * (entry & 7))) & 0xFF
}

/// Whether `pat` holds each of [`KERNEL_ENTRIES`]' types, byte for byte. `cpu::check_pat` and
/// an AP's start-up hold every processor to it.
#[must_use]
pub const fn holds_the_kernel_types(pat: u64) -> bool {
    let mut i = 0;
    while i < KERNEL_ENTRIES.len() {
        let (entry, needs) = KERNEL_ENTRIES[i];
        if pat_code(pat, entry) != needs.code() {
            return false;
        }
        i += 1;
    }
    true
}

/// The words of an AP's refusal for its PAT, on the serial port (`smp`'s start-up report; TASKS
/// item 274, R274-R2-6): `read` is the PAT the AP read after its trampoline's write, `kernels`
/// the kernel's PAT, the word its trampoline is given. If the AP read the kernel's word and that
/// word lacks one of [`KERNEL_ENTRIES`]' types, the fault is the word's, so the words name each
/// entry that lacks its type and the type it holds. Otherwise they give both values (the Founder
/// session's ruling of 2026-12-06 on C274-2's line).
#[derive(Clone, Copy, Debug)]
pub struct PatRefusal {
    /// The PAT the AP read after its trampoline's write.
    pub read: u64,
    /// The kernel's PAT.
    pub kernels: u64,
}

impl fmt::Display for PatRefusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self { read, kernels } = *self;
        if read != kernels || holds_the_kernel_types(kernels) {
            return write!(
                f,
                "its PAT is {read:#018x} after its trampoline wrote the kernel's, {kernels:#018x}"
            );
        }
        write!(
            f,
            "its PAT is {read:#018x}, which its trampoline wrote as the kernel's, and the kernel's \
             PAT itself lacks a type the kernel's tables select:"
        )?;
        let mut separator = " ";
        for (entry, needs) in KERNEL_ENTRIES {
            let code = pat_code(read, entry);
            if code != needs.code() {
                match MemType::from_pat(code) {
                    Some(held) => write!(
                        f,
                        "{separator}entry {entry} is {} ({code:02x}h), not {}",
                        held.name(),
                        needs.name()
                    )?,
                    None => write!(
                        f,
                        "{separator}entry {entry} holds the reserved encoding {code:02x}h, not {}",
                        needs.name()
                    )?,
                }
                separator = ", ";
            }
        }
        Ok(())
    }
}

/// What a page is, once its MTRR type and its PAT type are combined.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Effective {
    /// One of the memory types.
    Type(MemType),
    /// AMD's CD: uncacheable, with hits in the caches invalidated (APM §7.4, Table 7-11).
    CacheDisabled,
}

impl Effective {
    /// Its name in the boot log.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Type(t) => t.name(),
            Self::CacheDisabled => "cache-disabled (CD)",
        }
    }
}

/// The effective type of a page whose MTRR type is `mtrr` and whose PAT entry holds `pat`, by
/// `maker`'s table: Intel's SDM Table 14-7, AMD's APM Table 7-11. `None` for another maker, which
/// neither table covers, and for UC- as an MTRR type, which no MTRR holds.
#[must_use]
pub const fn effective(maker: Maker, mtrr: MemType, pat: MemType) -> Option<Effective> {
    use MemType::{Uc, UcMinus, Wb, Wc, Wp, Wt};
    let t = match maker {
        // SDM Table 14-7, by MTRR type, then PAT type.
        Maker::Intel => match (mtrr, pat) {
            (UcMinus, _) => return None,
            (_, Wc) => Wc,
            (_, Uc) | (Uc, _) => Uc,
            (Wc, UcMinus | Wb) | (Wp, UcMinus) => Wc,
            (Wc, Wt | Wp) | (Wt | Wb, UcMinus) => Uc,
            (Wt | Wp, Wt) | (Wt, Wb) | (Wb, Wt) => Wt,
            (Wt | Wb, Wp) | (Wp, Wb | Wp) => Wp,
            (Wb, Wb) => Wb,
        },
        // APM Table 7-11, by PAT type, then MTRR type.
        Maker::Amd => match (pat, mtrr) {
            (_, UcMinus) => return None,
            (Wc, _) => Wc,
            (_, Uc) => Uc,
            (UcMinus | Wb, Wc) => Wc,
            (Wp | Wb, Wp) | (Wp, Wb) => Wp,
            (Wt, Wt | Wb) | (Wb, Wt) => Wt,
            (Wb, Wb) => Wb,
            (Uc | UcMinus | Wp | Wt, _) => return Some(Effective::CacheDisabled),
        },
        Maker::Other => return None,
    };
    Some(Effective::Type(t))
}

/// MTRRdefType's E bit: the MTRRs are on (SDM §14.11.2.1; APM §7.7).
pub const DEF_TYPE_E: u64 = 1 << 11;
/// MTRRdefType's FE bit: the fixed ranges are on.
pub const DEF_TYPE_FE: u64 = 1 << 10;
/// MTRRcap's FIX bit: there are fixed ranges.
pub const CAP_FIX: u64 = 1 << 8;
/// A variable range's mask register's V bit: the pair is in use.
pub const MASK_VALID: u64 = 1 << 11;
/// The most variable ranges read; a processor with more is reported as undecided.
pub const MAX_VARIABLE: usize = 32;

/// What the MTRRs held when they were read: the fixed ranges in the order of their MSRs
/// (`FIX64K_00000`, `FIX16K_80000`, `FIX16K_A0000`, `FIX4K_C0000` to `FIX4K_F8000`), and each
/// variable range as its base and mask registers.
#[derive(Clone, Copy, Debug)]
pub struct Mtrrs {
    /// MTRRcap.
    pub cap: u64,
    /// MTRRdefType.
    pub def_type: u64,
    /// The eleven fixed-range registers, zero where there are none.
    pub fixed: [u64; 11],
    /// The first `count` variable ranges, base then mask.
    pub variable: [(u64, u64); MAX_VARIABLE],
    /// How many variable ranges were read.
    pub count: usize,
    /// The processor's physical-address width (CPUID 80000008h EAX bits 7:0).
    pub phys_bits: u32,
    /// Whose rules apply to the fixed ranges' type fields.
    pub maker: Maker,
}

/// The MTRR type of a range of pages.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RangeType {
    /// Every page has this type.
    One(MemType),
    /// Its pages have different types: no effective type is claimed for it (SDM §14.11.9: a large
    /// page over them is undefined).
    Mixed,
    /// A page's type is one the manuals leave undefined: an overlap of variable ranges that
    /// §14.11.4.1 does not decide, a reserved encoding, or more variable ranges than were read.
    Undefined,
}

impl RangeType {
    /// Its name in the boot log.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::One(t) => t.name(),
            Self::Mixed => "mixed, of more than one type",
            Self::Undefined => "of a type the manuals leave undefined",
        }
    }
}

impl Mtrrs {
    /// The MTRR type of the 4 KiB page holding `addr`, by SDM §14.11.4.1 and APM §7.7; `None`
    /// where it is undefined.
    #[must_use]
    pub fn page(&self, addr: u64) -> Option<MemType> {
        if self.def_type & DEF_TYPE_E == 0 {
            return Some(MemType::Uc);
        }
        if addr < 0x10_0000 && self.cap & CAP_FIX != 0 && self.def_type & DEF_TYPE_FE != 0 {
            let (register, field) = match addr {
                0..0x8_0000 => (0, addr >> 16),
                0x8_0000..0xC_0000 => (1 + ((addr - 0x8_0000) >> 17), (addr >> 14) & 7),
                _ => (3 + ((addr - 0xC_0000) >> 15), (addr >> 12) & 7),
            };
            let byte = (self.fixed[register as usize] >> (8 * field)) & 0xFF;
            // AMD's extended encoding keeps RdMem and WrMem in bits 4:3 (APM §7.9.1).
            let code = if matches!(self.maker, Maker::Amd) {
                byte & 7
            } else {
                byte
            };
            return MemType::from_mtrr(code);
        }
        if self.count > MAX_VARIABLE || self.count < (self.cap & 0xFF) as usize {
            return None;
        }
        let width = self.phys_bits.clamp(36, 52);
        let bits = ((1u64 << width) - 1) & !0xFFF;
        let (mut first, mut same, mut uc, mut wt_wb) = (None, true, false, true);
        for &(base, mask) in &self.variable[..self.count] {
            if mask & MASK_VALID == 0 || addr & mask & bits != base & mask & bits {
                continue;
            }
            let t = MemType::from_mtrr(base & 0xFF)?;
            same &= first.is_none_or(|f| f == t);
            first.get_or_insert(t);
            uc |= t == MemType::Uc;
            wt_wb &= matches!(t, MemType::Wt | MemType::Wb);
        }
        match first {
            None => MemType::from_mtrr(self.def_type & 0xFF),
            Some(t) if same => Some(t),
            Some(_) if uc => Some(MemType::Uc),
            Some(_) if wt_wb => Some(MemType::Wt),
            Some(_) => None,
        }
    }

    /// The MTRR type of the `bytes` from `base`, page by page, up to the end of the address space
    /// at most.
    #[must_use]
    pub fn range(&self, base: u64, bytes: u64) -> RangeType {
        let end = base.saturating_add(bytes);
        let mut seen = None;
        let mut mixed = false;
        let mut page = Some(base & !0xFFF);
        while let Some(at) = page.filter(|&at| at < end) {
            let Some(t) = self.page(at) else {
                return RangeType::Undefined;
            };
            mixed |= seen.is_some_and(|s| s != t);
            seen.get_or_insert(t);
            // The last page of the address space has none after it (review finding R274-10).
            page = at.checked_add(0x1000);
        }
        match seen {
            Some(t) if !mixed => RangeType::One(t),
            Some(_) => RangeType::Mixed,
            None => RangeType::Undefined,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::MemType::{Uc, UcMinus, Wb, Wc, Wp, Wt};
    use super::*;

    /// Each type's encoding is the one `from_pat` reads back, and the kernel's types are checked
    /// byte for byte, as `cpu::check_pat` checked them before they moved here: entry 0 06h,
    /// entry 1 01h and entry 3 00h, the other entries free.
    #[test]
    fn the_kernel_types_byte_for_byte() {
        for t in [Uc, UcMinus, Wb, Wc, Wp, Wt] {
            assert_eq!(MemType::from_pat(t.code()), Some(t));
        }
        let by_hand = |pat: u64| {
            pat & 0xFF == 0x06 && (pat >> 8) & 0xFF == 0x01 && (pat >> 24) & 0xFF == 0x00
        };
        for pat in [
            0x0007_0406_0007_0106_u64, // QEMU's firmware PAT, entry 1 write-combining
            0x0007_0406_0007_0406,     // the power-up PAT: entry 1 write-through
            0x0007_0406_0007_0006,     // entry 1 uncached
            0x0007_0406_0107_0106,     // entry 3 write-combining
            0x0007_0406_0007_0107,     // entry 0 UC-
            0x0007_0406_0807_0106,     // entry 3 with a reserved bit
            0xFFFF_FFFF_00FF_0106,     // the other entries anything
            0,
        ] {
            assert_eq!(holds_the_kernel_types(pat), by_hand(pat), "{pat:#x}");
        }
        assert_eq!(pat_code(0x0807_0605_0403_0201, 7), 0x08);
    }

    /// An AP refused for its PAT: when it read the kernel's own word and that word lacks a type,
    /// the line names each such entry and what it holds (C274-2's form); when it read another
    /// value, the line gives both (C274-5's form).
    #[test]
    fn a_pat_refusal_names_the_word_or_both_values() {
        let words = |read, kernels| alloc::format!("{}", PatRefusal { read, kernels });
        // C274-2: the kernel's word is the power-up PAT, entry 1 write-through.
        assert_eq!(
            words(0x0007_0406_0007_0406, 0x0007_0406_0007_0406),
            "its PAT is 0x0007040600070406, which its trampoline wrote as the kernel's, and the \
             kernel's PAT itself lacks a type the kernel's tables select: entry 1 is write-through \
             (04h), not write-combining"
        );
        // C274-5: the AP read entry 1 uncached; the kernel's word is right.
        assert_eq!(
            words(0x0007_0406_0007_0006, 0x0007_0406_0007_0106),
            "its PAT is 0x0007040600070006 after its trampoline wrote the kernel's, \
             0x0007040600070106"
        );
        // Two entries wrong, one of them with a reserved encoding, each named in order.
        assert_eq!(
            words(0x0007_0406_0207_0105, 0x0007_0406_0207_0105),
            "its PAT is 0x0007040602070105, which its trampoline wrote as the kernel's, and the \
             kernel's PAT itself lacks a type the kernel's tables select: entry 0 is \
             write-protected (05h), not write-back, entry 3 holds the reserved encoding 02h, not \
             uncached"
        );
        // Values that differ keep both, even when the kernel's word lacks a type too.
        assert_eq!(
            words(0x0007_0406_0007_0106, 0x0007_0406_0007_0406),
            "its PAT is 0x0007040600070106 after its trampoline wrote the kernel's, \
             0x0007040600070406"
        );
        // The same value with the kernel's types: no reason in the word, so both values.
        assert_eq!(
            words(0x0007_0406_0007_0106, 0x0007_0406_0007_0106),
            "its PAT is 0x0007040600070106 after its trampoline wrote the kernel's, \
             0x0007040600070106"
        );
    }

    /// SDM 325384-093 Vol. 3A §14.5.2.2, Table 14-7: one case per row, (MTRR, PAT) to effective,
    /// the PAT types in the table's order.
    #[test]
    fn intel_table_14_7_row_by_row() {
        let pats = [Uc, UcMinus, Wc, Wt, Wb, Wp];
        let rows: [(MemType, [MemType; 6]); 5] = [
            (Uc, [Uc, Uc, Wc, Uc, Uc, Uc]),
            (Wc, [Uc, Wc, Wc, Uc, Wc, Uc]),
            (Wt, [Uc, Uc, Wc, Wt, Wt, Wp]),
            (Wb, [Uc, Uc, Wc, Wt, Wb, Wp]),
            (Wp, [Uc, Wc, Wc, Wt, Wp, Wp]),
        ];
        let mut n = 0;
        for (mtrr, row) in rows {
            for (pat, want) in pats.into_iter().zip(row) {
                assert_eq!(
                    effective(Maker::Intel, mtrr, pat),
                    Some(Effective::Type(want)),
                    "MTRR {mtrr:?}, PAT {pat:?}"
                );
                n += 1;
            }
        }
        assert_eq!(n, 30);
    }

    /// AMD APM Vol. 2 r3.46 §7.8.5, Table 7-11: one case per (PAT, MTRR) pair of its rows, the
    /// table's CD written as `None` here.
    #[test]
    fn amd_table_7_11_row_by_row() {
        let mtrrs = [Uc, Wc, Wp, Wt, Wb];
        let rows: [(MemType, [Option<MemType>; 5]); 6] = [
            (Uc, [Some(Uc), None, None, None, None]),
            (UcMinus, [Some(Uc), Some(Wc), None, None, None]),
            (Wc, [Some(Wc); 5]),
            (Wp, [Some(Uc), None, Some(Wp), None, Some(Wp)]),
            (Wt, [Some(Uc), None, None, Some(Wt), Some(Wt)]),
            (Wb, [Some(Uc), Some(Wc), Some(Wp), Some(Wt), Some(Wb)]),
        ];
        let mut n = 0;
        for (pat, row) in rows {
            for (mtrr, want) in mtrrs.into_iter().zip(row) {
                let want = want.map_or(Effective::CacheDisabled, Effective::Type);
                assert_eq!(
                    effective(Maker::Amd, mtrr, pat),
                    Some(want),
                    "PAT {pat:?}, MTRR {mtrr:?}"
                );
                n += 1;
            }
        }
        assert_eq!(n, 30);
    }

    /// PAT write-combining is write-combining whatever the MTRRs say, by both tables. No table
    /// for another maker, and none for UC- as an MTRR type.
    #[test]
    fn pat_write_combining_wins_by_both_tables() {
        for mtrr in [Uc, Wc, Wt, Wp, Wb] {
            for maker in [Maker::Intel, Maker::Amd] {
                assert_eq!(effective(maker, mtrr, Wc), Some(Effective::Type(Wc)));
            }
            assert_eq!(effective(Maker::Other, mtrr, Wc), None);
        }
        for maker in [Maker::Intel, Maker::Amd] {
            assert_eq!(effective(maker, UcMinus, Wb), None);
        }
    }

    #[test]
    fn encodings() {
        for (code, t) in [(0, Uc), (1, Wc), (4, Wt), (5, Wp), (6, Wb), (7, UcMinus)] {
            assert_eq!(MemType::from_pat(code), Some(t));
        }
        for code in [2, 3, 8, 0xFF] {
            assert_eq!(MemType::from_pat(code), None);
        }
        assert_eq!(MemType::from_mtrr(7), None);
    }

    /// MTRRs on with the default type `default`, VCNT 10, 46 address bits, `ranges` in use.
    fn mtrrs(default: u64, ranges: &[(u64, u64)]) -> Mtrrs {
        let mut variable = [(0, 0); MAX_VARIABLE];
        variable[..ranges.len()].copy_from_slice(ranges);
        Mtrrs {
            cap: CAP_FIX | 10,
            def_type: DEF_TYPE_E | DEF_TYPE_FE | default,
            fixed: [0x0606_0606_0606_0606; 11],
            variable,
            count: 10,
            phys_bits: 46,
            maker: Maker::Intel,
        }
    }

    /// R274-10 of the review: a range in the last pages of the address space ends there, with no
    /// overflow (host tests run with overflow checks, as the kernel does).
    #[test]
    fn a_range_at_the_top_of_the_address_space_ends_there() {
        let m = mtrrs(6, &[]);
        assert_eq!(m.range(u64::MAX - 0xFFF, 0x1000), RangeType::One(Wb));
        assert_eq!(m.range(u64::MAX - 0x2FFF, 0x10_0000), RangeType::One(Wb));
        assert_eq!(m.range(u64::MAX, 1), RangeType::One(Wb));
    }

    /// A variable range of `size` bytes (a power of two) at `base`, of type `t`.
    fn range(base: u64, size: u64, t: u64) -> (u64, u64) {
        (base | t, (!(size - 1) & ((1 << 46) - 1)) | MASK_VALID)
    }

    /// SDM §14.11.4.1 and APM §7.7: the default where nothing matches, one range's type, the same
    /// type twice, UC over anything, WT over WB, anything else undefined; MTRRs off is UC.
    #[test]
    fn overlaps_follow_the_precedence_rules() {
        let fb = 0xC000_0000;
        let m = mtrrs(6, &[range(0x8000_0000, 1 << 31, 0)]);
        assert_eq!(m.range(fb, 4 << 20), RangeType::One(Uc));
        assert_eq!(m.page(0x4000_0000), Some(Wb), "the default");
        let wc = mtrrs(6, &[range(fb, 1 << 24, 1)]);
        assert_eq!(wc.range(fb, 4 << 20), RangeType::One(Wc));
        let twice = mtrrs(0, &[range(fb, 1 << 24, 1), range(fb, 1 << 22, 1)]);
        assert_eq!(twice.page(fb), Some(Wc));
        let uc = mtrrs(6, &[range(fb, 1 << 24, 1), range(fb, 1 << 22, 0)]);
        assert_eq!(uc.page(fb), Some(Uc));
        let uc_last = mtrrs(
            6,
            &[
                range(fb, 1 << 24, 1),
                range(fb, 1 << 23, 4),
                range(fb, 1 << 22, 0),
            ],
        );
        assert_eq!(
            uc_last.page(fb),
            Some(Uc),
            "UC wins even after an undecided pair"
        );
        let wt = mtrrs(0, &[range(fb, 1 << 24, 6), range(fb, 1 << 22, 4)]);
        assert_eq!(wt.page(fb), Some(Wt));
        let odd = mtrrs(0, &[range(fb, 1 << 24, 1), range(fb, 1 << 22, 6)]);
        assert_eq!(odd.page(fb), None);
        assert_eq!(odd.range(fb, 4 << 20), RangeType::Undefined);
        let mixed = mtrrs(6, &[range(fb, 1 << 21, 1)]);
        assert_eq!(mixed.range(fb, 4 << 20), RangeType::Mixed);
        let invalid = mtrrs(6, &[(fb | 1, !((1u64 << 24) - 1) & ((1 << 46) - 1))]);
        assert_eq!(invalid.page(fb), Some(Wb), "a pair without V is not used");
        let mut off = wc;
        off.def_type &= !DEF_TYPE_E;
        assert_eq!(off.range(fb, 4 << 20), RangeType::One(Uc));
        let mut few = wc;
        few.count = 2;
        assert_eq!(few.page(fb), None, "VCNT says more ranges than were read");
    }

    /// The first MiB is the fixed ranges' while FE is set, and AMD's RdMem and WrMem bits do not
    /// change the type.
    #[test]
    fn the_first_mebibyte_is_the_fixed_ranges() {
        let mut m = mtrrs(6, &[range(0, 1 << 20, 0)]);
        m.fixed[2] = 0x0101_0101_0101_0101; // A0000-BFFFF write-combining
        m.fixed[10] = 0x0505_0505_0505_0505; // F8000-FFFFF write-protected
        assert_eq!(m.page(0xA_0000), Some(Wc));
        assert_eq!(m.page(0xB_F000), Some(Wc));
        assert_eq!(m.page(0xF_F000), Some(Wp));
        assert_eq!(m.page(0x9_F000), Some(Wb));
        m.fixed[0] = 0x1E; // RdMem, WrMem and WB in the first 64 KiB
        assert_eq!(m.page(0), None, "reserved bits by Intel's encoding");
        m.maker = Maker::Amd;
        assert_eq!(m.page(0), Some(Wb));
        m.def_type &= !DEF_TYPE_FE;
        assert_eq!(m.page(0xA_0000), Some(Uc), "the variable range then");
    }
}
